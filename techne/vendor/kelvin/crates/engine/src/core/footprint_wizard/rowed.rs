// Port of KiCad 10.0.8 pcbnew/python/plugins/sdip_wizard.py (RowedGridArray, RowedFootprint, SDIPWizard, SOICWizard).

use crate::pcb::layer::F_CRTYD;
use crate::pcb::pad::Pad;
use crate::pcb::padstack::PadShape;

use super::draw::{Draw, Flip};
use super::pads::{PadArray, smd_pad, th_pad};
use super::{Num, Param, Params, TEXT_SIZE, Units, WizardDef, from_mm, put_on_grid_mm, set_attributes};

pub(super) const SDIP: WizardDef = WizardDef {
    name: "S-DIP",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "Single/Dual Inline Package Footprint Wizard",
    parameters: sdip_parameters,
    check,
    value: sdip_value,
    build: |params, draw| build(params, draw, true),
};

pub(super) const SOIC: WizardDef = WizardDef {
    name: "SOIC",
    reference_prefix: super::REFERENCE_PREFIX,
    description: "SOIC, MSOP, SSOP, TSSOP, etc, footprint wizard",
    parameters: soic_parameters,
    check,
    value: soic_value,
    build: |params, draw| build(params, draw, false),
};

const PAD_COUNT: &str = "pad count";
const ROW_COUNT: &str = "row count";
const ROW_SPACING: &str = "row spacing";
const PAD_LENGTH: &str = "pad length";
const PAD_WIDTH: &str = "pad width";
const PAD_PITCH: &str = "pad pitch";
const SILKSCREEN_INSIDE: &str = "silk screen inside";
const OUTLINE_X_MARGIN: &str = "outline x margin";
const OUTLINE_Y_MARGIN: &str = "outline y margin";

fn common_parameters() -> Vec<Param> {
    vec![
        Param::new("Pads", PAD_COUNT, Units::Integer, "24"),
        Param::new("Pads", ROW_COUNT, Units::Integer, "2").min(Num::Int(1)).max(Num::Int(2)),
        Param::new("Body", SILKSCREEN_INSIDE, Units::Bool, "False"),
        Param::new("Body", OUTLINE_X_MARGIN, Units::Mm, "0.5"),
        Param::new("Body", OUTLINE_Y_MARGIN, Units::Mm, "0.5"),
    ]
}

fn sdip_parameters() -> Vec<Param> {
    let mut list = common_parameters();
    list.extend([
        Param::new("Pads", PAD_PITCH, Units::Mm, "2.54"),
        Param::new("Pads", PAD_WIDTH, Units::Mm, "1.2"),
        Param::new("Pads", PAD_LENGTH, Units::Mm, "2"),
        Param::new("Pads", ROW_SPACING, Units::Mm, "7.52"),
        Param::new("Pads", "drill size", Units::Mm, "0.8"),
    ]);
    list
}

fn soic_parameters() -> Vec<Param> {
    let mut list = common_parameters();
    list.extend([
        Param::new("Pads", PAD_PITCH, Units::Mm, "1.27"),
        Param::new("Pads", PAD_WIDTH, Units::Mm, "0.6"),
        Param::new("Pads", PAD_LENGTH, Units::Mm, "2.2"),
        Param::new("Pads", ROW_SPACING, Units::Mm, "5.2"),
    ]);
    list
}

fn check(params: &mut Params) {
    let rows = params.num("Pads", ROW_COUNT) as i64;
    params.check_param("Pads", PAD_COUNT, None, None, Some(rows), Some("Pads must be multiple of row count"));
}

fn iu_to_mils(iu: i64) -> i64 {
    let mils = iu as f64 / crate::pcb::units::IU_PER_MILS;
    (if mils < 0.0 { mils - 0.5 } else { mils + 0.5 }) as i64
}

fn sdip_value(params: &Params) -> String {
    let rows = params.num("Pads", ROW_COUNT) as i64;
    let pad_count = params.num("Pads", PAD_COUNT) as i64;
    let row_dist_mil = iu_to_mils(params.num("Pads", ROW_SPACING) as i64);
    let pad_shape = if params.num("Pads", PAD_WIDTH) != params.num("Pads", PAD_LENGTH) { "_ELL" } else { "" };
    if rows == 1 {
        return format!("SIP-{pad_count}");
    }
    format!("DIP-{pad_count}_{row_dist_mil}{pad_shape}")
}

fn soic_value(params: &Params) -> String {
    format!("SOIC-{}", params.num("Pads", PAD_COUNT) as i64)
}

fn rowed_pad(params: &Params, through_hole: bool) -> Pad {
    let pad_length = params.num("Pads", PAD_LENGTH);
    let pad_width = params.num("Pads", PAD_WIDTH);
    if through_hole {
        let shape = if pad_length != pad_width { PadShape::Oval } else { PadShape::Circle };
        th_pad(pad_length, pad_width, params.num("Pads", "drill size"), shape, 0.0)
    } else {
        smd_pad(pad_length, pad_width, PadShape::Rectangle, 0.0)
    }
}

fn build(params: &Params, draw: &mut Draw, through_hole: bool) {
    let num_pads = params.num("Pads", PAD_COUNT);
    let pad_length = params.num("Pads", PAD_LENGTH);
    let pad_width = params.num("Pads", PAD_WIDTH);
    let row_pitch = params.num("Pads", ROW_SPACING);
    let pad_pitch = params.num("Pads", PAD_PITCH);
    let num_rows = params.num("Pads", ROW_COUNT);
    let pads_per_row = (num_pads / num_rows).floor() as i64;

    let array = PadArray::new(rowed_pad(params, through_hole));
    let pad_count = pads_per_row * num_rows as i64;
    array.grid(draw, pads_per_row, num_rows as i64, pad_pitch, row_pitch, (0.0, 0.0), &|_, x, y| {
        if num_rows as i64 == 1 {
            (x + 1).to_string()
        } else if y % 2 == 0 {
            (pad_count - x).to_string()
        } else {
            (x + 1).to_string()
        }
    });

    let h_size = pad_pitch * (num_pads / num_rows - 1.0);
    let v_size = row_pitch * (num_rows - 1.0);
    let pin1_pos_y = -v_size / 2.0;
    let pin1_pos_x = -h_size / 2.0;

    let ssx_offset = -pad_width / 2.0 - params.num("Body", OUTLINE_X_MARGIN);
    let mut ssy_offset = -pad_length / 2.0 - params.num("Body", OUTLINE_Y_MARGIN);
    if params.truth("Body", SILKSCREEN_INSIDE) {
        ssy_offset *= -1.0;
    }
    let ssx = -pin1_pos_x - ssx_offset;
    let ssy = -pin1_pos_y - ssy_offset;

    let cmargin = draw.line_thickness();
    draw.set_line_thickness(from_mm(0.12));
    if through_hole {
        if num_rows as i64 == 2 {
            let notch_width = ssy / 1.5;
            let notch_height = draw.line_thickness() * 3.0;
            draw.notched_box(0.0, 0.0, ssy * 2.0, ssx * 2.0, notch_width, notch_height, -90.0);
        } else {
            draw.box_(0.0, 0.0, ssx * 2.0, ssy * 2.0);
            let line_x = (num_pads / 2.0 - 1.0) * pad_pitch;
            draw.vline(-line_x, -ssy, ssy * 2.0);
        }
    } else {
        let setback = from_mm(0.8).min(ssy);
        draw.box_with_diagonal_at_corner(0.0, 0.0, ssx * 2.0, ssy * 2.0, setback, Flip::Y);
    }

    draw.set_layer(F_CRTYD);
    let cclearance = from_mm(0.25);
    let sizex = put_on_grid_mm((-pin1_pos_x + cclearance) * 2.0 + pad_width, 0.02);
    let sizey = put_on_grid_mm((-pin1_pos_y + cclearance) * 2.0 + pad_length, 0.02);
    draw.set_line_thickness(from_mm(0.05));
    draw.box_(0.0, 0.0, sizex, sizey);
    draw.set_line_thickness(from_mm(cmargin));

    let text_size = TEXT_SIZE;
    if num_rows as i64 == 1 {
        let text_py = ssy + text_size;
        draw.value(0.0, -text_py, text_size, 0.0);
        draw.reference(0.0, text_py, text_size, 0.0);
    } else {
        let text_px = ssx + text_size;
        draw.value(0.0, 0.0, text_size, 0.0);
        draw.reference(-text_px, 0.0, text_size, 90.0);
    }
    set_attributes(draw, !through_hole);
}
