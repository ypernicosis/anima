// Port of KiCad 10.0.8 pcbnew/board_stackup_manager/board_stackup_reporter.cpp.

use crate::libeval::units::{EdaDataType, EdaUnits, PCB_IU_SCALE, ui_double_2_str};
use crate::properties::units::string_from_value;

use super::board::Board;
use super::setup::{Stackup, StackupItem, StackupItemType};

pub fn build_stackup_report(board: &Board, items: &[StackupItem], stackup: &Stackup, units: EdaUnits) -> String {
    let mut report = String::new();
    for item in items {
        let dielectric = item.item_type == StackupItemType::Dielectric;
        if dielectric {
            let sublayer_text = if item.sublayers.is_empty() { String::new() } else { format!("\n  sublayer \"1/{}\"", item.sublayers.len()) };
            report.push_str(&format!("layer \"Dielectric {}\" type \"{}\"{}", item.dielectric_layer_id, item.type_name, sublayer_text));
        } else {
            report.push_str(&format!("layer \"{}\" type \"{}\"", board.layer_name(item.layer), item.type_name));
        }
        if item.is_color_editable() {
            report.push_str(&format!(" Color \"{}\"", item.sublayers.first().map_or("", |prms| prms.color.as_str())));
        }
        for (index, prms) in item.sublayers.iter().enumerate() {
            if index > 0 {
                report.push_str(&format!("\n  sublayer \"{}/{}\"", index + 1, item.sublayers.len()));
            }
            if item.is_thickness_editable() {
                report.push_str(&format!(" Thickness {}", string_from_value(&PCB_IU_SCALE, units, f64::from(prms.thickness), true, EdaDataType::Distance)));
                if dielectric && prms.thickness_locked {
                    report.push_str(" Locked");
                }
            }
            if item.is_material_editable() {
                report.push_str(&format!(" Material \"{}\"", prms.material));
            }
            if item.has_epsilon_r_value() {
                report.push_str(&format!(" EpsilonR {}", ui_double_2_str(prms.epsilon_r)));
                report.push_str(&format!(" LossTg {}", ui_double_2_str(prms.loss_tangent)));
            }
        }
        report.push('\n');
    }
    report.push_str(&format!("Finish \"{}\"", stackup.finish_type));
    if stackup.has_dielectric_constrains {
        report.push_str(" Option \"Impedance Controlled\"");
    }
    if stackup.edge_plating {
        report.push_str(" Option \"Plated edges\"");
    }
    if stackup.edge_connector_constraints != 0 {
        let bevelled = if stackup.edge_connector_constraints == 2 { ",bevelled" } else { "" };
        report.push_str(&format!(" EdgeConnector \"yes{bevelled}\""));
    }
    report.push('\n');
    report
}
