// Port of KiCad 10.0.8 eeschema/sim/simulator_frame_ui.cpp (UpdateMeasurement, applyUserDefinedSignals,
// applyTuners, DoFourier), without the grids.

use std::collections::BTreeMap;

use crate::sch::netlist::spice::SpiceExporter;
use crate::sim::generator::SpiceGenerator;
use crate::sim::spice_value::{SpiceValue, SpiceValueFormat};

use super::{SimType, type_to_name};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunExtras {
    pub user_defined_signals: BTreeMap<i32, String>,
    pub measurements: Vec<String>,
    pub tuners: Vec<(String, f64)>,
    pub fourier: Vec<(String, String)>,
    pub cancel: super::ngspice::CancelFlag,
    pub live: super::ngspice::Live<super::frame::Simulation>,
}

fn measure_params(text: &str) -> Option<(&str, &str, &str)> {
    let rest = text.trim_start_matches(' ');
    let func_len = rest.find(|c: char| !(c.is_ascii_alphabetic() || c == '_')).unwrap_or(rest.len());
    if func_len == 0 {
        return None;
    }
    let (func, rest) = rest.split_at(func_len);
    let after_spaces = rest.trim_start_matches(' ');
    if after_spaces.len() == rest.len() {
        return None;
    }
    let type_len = after_spaces.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(after_spaces.len());
    let (signal_type, rest) = after_spaces.split_at(type_len);
    let inside = rest.strip_prefix('(')?;
    let device_len = inside.find(')')?;
    if device_len == 0 {
        return None;
    }
    Some((func, signal_type, &inside[..device_len]))
}

pub fn measurement_result_name(row: usize) -> String {
    format!("meas_result_{row}")
}

pub fn parse_measurement(sim_type: SimType, text: &str) -> (String, Option<String>) {
    let Some((func, signal_type, device_name)) = measure_params(text) else {
        return (text.to_string(), None);
    };
    let func = func.to_uppercase();
    let signal_type = signal_type.to_uppercase();
    let mut text = text.to_string();
    let mut units = if signal_type.ends_with("DB") {
        "dB".to_string()
    } else if signal_type.starts_with('I') {
        "A".to_string()
    } else if signal_type.starts_with('P') {
        text = format!("{func} {device_name}:power");
        "W".to_string()
    } else {
        "V".to_string()
    };
    if func.ends_with("_AT") {
        units = if matches!(sim_type, SimType::Ac | SimType::Sp) { "Hz" } else { "s" }.to_string();
    } else if func.starts_with("INTEG") {
        match sim_type {
            SimType::Tran if signal_type.starts_with('P') => units = "J".to_string(),
            SimType::Tran => units.push_str(".s"),
            SimType::Ac | SimType::Sp | SimType::Disto | SimType::Noise | SimType::Fft | SimType::Sens => units.push_str("·Hz"),
            _ => units.push_str("·?"),
        }
    }
    (text, Some(units))
}

pub fn measure_commands(sim_type: SimType, row: usize, text: &str) -> [String; 2] {
    let cmd = format!("meas {} {} {text}", type_to_name(sim_type, true), measurement_result_name(row));
    [format!("echo {cmd}"), cmd]
}

pub fn measurement_text(result: Option<f64>, format: &SpiceValueFormat) -> String {
    match result {
        Some(value) => SpiceValue::new(value, crate::sim::spice_value::PFX_NONE).to_formatted_string(format),
        None => "?".to_string(),
    }
}

fn is_netname_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '+' | '-' | '~' | '.')
}

pub fn quote_net_names(expression: &str, netnames: &[String]) -> String {
    let chars: Vec<char> = expression.chars().collect();
    let mut mask = vec![false; chars.len()];
    for netname in netnames {
        let name: Vec<char> = netname.chars().collect();
        if name.is_empty() || name.len() > chars.len() {
            continue;
        }
        for pos in 0..=chars.len() - name.len() {
            if chars[pos..pos + name.len()] == name[..] {
                mask[pos..pos + name.len()].iter_mut().for_each(|m| *m = true);
            }
        }
    }
    for i in 0..chars.len() {
        if !mask[i] || (i > 0 && mask[i - 1]) {
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() {
            if mask[j] {
                j += 1;
            } else if is_netname_char(chars[j]) {
                mask[j] = true;
                j += 1;
            } else {
                break;
            }
        }
    }
    let mut quoted = String::new();
    let mut start_quote = true;
    for (i, c) in chars.iter().enumerate() {
        if mask[i] && start_quote {
            quoted.push('"');
            start_quote = false;
        } else if !mask[i] && !start_quote {
            quoted.push('"');
            start_quote = true;
        }
        quoted.push(*c);
    }
    if !start_quote {
        quoted.push('"');
    }
    quoted
}

pub fn user_signal_commands(signals: &BTreeMap<i32, String>, netnames: &[String]) -> Vec<String> {
    signals
        .iter()
        .flat_map(|(id, signal)| [format!("echo let user{id} = {signal}"), format!("let user{id} = {}", quote_net_names(signal, netnames))])
        .collect()
}

pub fn tuner_commands(exporter: &SpiceExporter, tuners: &[(String, f64)]) -> (Vec<String>, Vec<String>) {
    let (mut commands, mut messages) = (Vec::new(), Vec::new());
    for (reference, value) in tuners {
        match exporter.items().iter().find(|(item, _)| item.ref_name == *reference) {
            Some((item, model)) if model.get_tuner_param().is_some() => commands.push(SpiceGenerator::new(model).tuner_command(item, *value)),
            Some(_) => messages.push(format!("{reference} is not tunable")),
            None => messages.push(format!("{reference} not found")),
        }
    }
    (commands, messages)
}

pub fn fourier_command(signal: &str, fundamental: &str) -> String {
    format!("fourier {} {signal}", SpiceValue::parse(fundamental).to_spice_string())
}
