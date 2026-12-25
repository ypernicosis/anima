// Port of KiCad 10.0.8 pcbnew/python/plugins/microMatch_connectors.py.

use crate::pcb::layer::{F_CRTYD, F_FAB};
use crate::pcb::padstack::PadShape;

use super::pads::{PadArray, smd_pad};
use super::{Param, Params, TEXT_SIZE, Units, WizardDef, from_mm, set_attributes};

pub(super) const MICROMATCH: WizardDef = WizardDef {
    name: "Micromatch SMD connectors",
    description: "Micromatch (with lock and w/o lock), footprint wizard",
    reference_prefix: super::REFERENCE_PREFIX,
    parameters,
    check: |_| {},
    value,
    build,
};

const PAD_COUNT: &str = "pad count";
const ROW_SPACING: &str = "row spacing";
const PAD_LENGTH: &str = "pad length";
const PAD_WIDTH: &str = "pad width";
const PAD_PITCH: &str = "pad pitch";
const STAGGER_OFFSET: &str = "stagger_offset";
const WITH_LOCK: &str = "draw lock";

fn parameters() -> Vec<Param> {
    vec![
        Param::new("Body", WITH_LOCK, Units::Bool, "True"),
        Param::new("Pads", PAD_COUNT, Units::Integer, "8").multiple(2),
        Param::new("Pads", PAD_WIDTH, Units::Mm, "1.5"),
        Param::new("Pads", PAD_LENGTH, Units::Mm, "3.0"),
        Param::new("Pads", PAD_PITCH, Units::Mm, "2.54"),
        Param::new("Pads", ROW_SPACING, Units::Mm, "5.2"),
        Param::new("Pads", STAGGER_OFFSET, Units::Mm, "1.27"),
    ]
}

fn value(params: &Params) -> String {
    format!("ConnectorMicromatch-{}", params.num("Pads", PAD_COUNT) as i64)
}

fn build(params: &Params, draw: &mut super::Draw) {
    let pad_count = params.num("Pads", PAD_COUNT) as i64;
    let pad_length = params.num("Pads", PAD_LENGTH);
    let pad_width = params.num("Pads", PAD_WIDTH);
    let row_pitch = params.num("Pads", ROW_SPACING);
    let pad_pitch = params.num("Pads", PAD_PITCH);
    let stagger_offset = params.num("Pads", STAGGER_OFFSET);
    let draw_with_lock = params.truth("Body", WITH_LOCK);

    draw.footprint.lib_description = value(params);
    set_attributes(draw, true);

    let array = PadArray::new(smd_pad(pad_length, pad_width, PadShape::Rectangle, 0.0));
    array.staggered_z_grid(draw, pad_count, 2, row_pitch, pad_pitch, stagger_offset);

    let width = from_mm(1.92) + (pad_count as f64 * pad_pitch) / 2.0;
    let height = from_mm(5.0);
    let half_w = width / 2.0;
    let half_h = height / 2.0;
    let half_pitch = pad_pitch / 2.0;

    draw.set_line_thickness(from_mm(0.12));
    draw.polyline(&[[-half_w + from_mm(0.5), -half_h], [-half_w, -half_h], [-half_w, half_h], [-half_w + from_mm(0.5) + half_pitch, half_h]], None, None);
    if draw_with_lock {
        draw.polyline(
            &[
                [half_w - from_mm(0.5) - half_pitch, -half_h],
                [half_w, -half_h],
                [half_w, -half_h + from_mm(1.25)],
                [half_w - from_mm(0.7), -half_h + from_mm(1.25)],
                [half_w - from_mm(0.7), half_h - from_mm(1.25)],
                [half_w, half_h - from_mm(1.25)],
                [half_w, half_h],
                [half_w - from_mm(0.5), half_h],
            ],
            None,
            None,
        );
    } else {
        draw.polyline(&[[half_w - from_mm(0.5) - half_pitch, -half_h], [half_w, -half_h], [half_w, half_h], [half_w - from_mm(0.5), half_h]], None, None);
    }

    draw.set_layer(F_CRTYD);
    draw.set_line_thickness(from_mm(0.05));
    let box_w = width + from_mm(0.5);
    let box_h = row_pitch + pad_length + from_mm(0.5);
    draw.box_(0.0, 0.0, box_w, box_h);

    let text_size = TEXT_SIZE;
    let text_offset = box_h / 2.0 + text_size;
    draw.value(0.0, text_offset, text_size, 0.0);
    draw.reference(0.0, -text_offset, text_size, 0.0);
    draw.add_text("${REFERENCE}", F_FAB, text_size);
}
