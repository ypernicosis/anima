// Port of KiCad 10.0.8 pcbnew/exporters/step/step_pcb_model.cpp (s_soldermaskColors, colorFromStackup) and pcbnew/board_stackup_manager/stackup_predefined_prms.cpp (dielectricColors, GetStandardColors).

use crate::pcb::setup::StackupItemType;
use crate::settings::color4d::Color4d;

const SOLDERMASK_OPACITY: f32 = 0.83;

const SOLDERMASK_COLORS: &[(&str, [u8; 3])] = &[
    ("Not specified", [20, 51, 36]),
    ("Green", [20, 51, 36]),
    ("Red", [181, 19, 21]),
    ("Blue", [2, 59, 162]),
    ("Purple", [32, 2, 53]),
    ("Black", [11, 11, 11]),
    ("White", [245, 245, 245]),
    ("Yellow", [194, 195, 0]),
    ("User defined", [128, 128, 128]),
];

const DIELECTRIC_COLORS: &[(&str, [u8; 3])] = &[
    ("Not specified", [80, 80, 80]),
    ("FR4 natural", [109, 116, 75]),
    ("PTFE natural", [252, 252, 250]),
    ("Polyimide", [205, 130, 0]),
    ("Phenolic natural", [92, 17, 6]),
    ("Aluminum", [213, 213, 213]),
    ("User defined", [128, 128, 128]),
];

pub fn color_from_stackup(item_type: StackupItemType, name: &str) -> Option<[f32; 4]> {
    if name.is_empty() || name == "Not specified" {
        return None;
    }
    if name.starts_with('#') {
        let color = Color4d::from_string(name);
        return Some([color.r as f32, color.g as f32, color.b as f32, color.a as f32]);
    }
    let table = match item_type {
        StackupItemType::SolderMask | StackupItemType::Silkscreen => SOLDERMASK_COLORS,
        StackupItemType::Dielectric => DIELECTRIC_COLORS,
        _ => return None,
    };
    let [r, g, b] = table.iter().find(|(candidate, _)| *candidate == name)?.1;
    let alpha = if item_type == StackupItemType::SolderMask { SOLDERMASK_OPACITY } else { 1.0 };
    Some([f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, alpha])
}

pub fn darken(color: [f32; 4], factor: f32) -> [f32; 4] {
    [color[0] * (1.0 - factor), color[1] * (1.0 - factor), color[2] * (1.0 - factor), color[3]]
}
