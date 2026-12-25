// Port of KiCad 10.0.8 eeschema/sim/spice_circuit_model.cpp.

use crate::sch::netlist::spice::SpiceExporter;
use crate::sim::spice_value::SpiceValue;

use super::{SimType, trace};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DcParams {
    pub source: String,
    pub vstart: SpiceValue,
    pub vend: SpiceValue,
    pub vincrement: SpiceValue,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PzCommand {
    pub transfer_function: String,
    pub input: String,
    pub input_ref: String,
    pub output: String,
    pub output_ref: String,
    pub poles: bool,
    pub zeros: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NoiseCommand {
    pub output: String,
    pub reference: String,
    pub source: String,
    pub scale: String,
    pub pts: SpiceValue,
    pub f_start: SpiceValue,
    pub f_stop: SpiceValue,
    pub save_all: bool,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn tokens<'t>(text: &'t str, delims: &str) -> Vec<&'t str> {
    text.split(|c| delims.contains(c)).filter(|token| !token.is_empty()).collect()
}

fn mid(text: &str, start: usize) -> &str {
    text.char_indices().nth(start).map_or("", |(at, _)| &text[at..])
}

fn internal_dev_parameter(vector: &str) -> Option<(&str, &str)> {
    let inner = vector.strip_prefix('@')?.strip_suffix(']')?;
    let (device, param) = inner.split_once('[')?;
    let device_ok = device.chars().all(|c| is_word(c) || c == '.' || c == '+');
    let param_ok = param.chars().all(is_word);
    (device_ok && param_ok).then_some((device, param))
}

pub fn vector_to_signal(vector: &str) -> (u32, String) {
    const BRANCH: &str = "#branch";
    const POWER: &str = ":power";
    match internal_dev_parameter(vector) {
        None => {
            if let Some(name) = vector.strip_suffix(BRANCH) {
                (trace::CURRENT, format!("I({name})"))
            } else if let Some(name) = vector.strip_suffix(POWER) {
                (trace::POWER, format!("P({name})"))
            } else {
                (trace::VOLTAGE, format!("V({vector})"))
            }
        }
        Some((device, param)) => {
            let mut chars = param.chars();
            match chars.next() {
                Some(first) if first.to_lowercase().next() == Some('i') => {
                    (trace::CURRENT, format!("I{}({})", chars.as_str(), device.to_uppercase()))
                }
                _ => (trace::UNKNOWN, String::new()),
            }
        }
    }
}

pub fn sch_text_sim_command(exporter: &mut SpiceExporter) -> String {
    exporter.read_directives();
    let mut sim_cmd = String::new();
    for directive in exporter.directives() {
        if is_sim_command(directive) {
            sim_cmd.push_str(directive);
            sim_cmd.push_str("\r\n");
        }
    }
    sim_cmd.trim_end().to_string()
}

pub fn is_sim_command(cmd: &str) -> bool {
    command_to_sim_type(cmd) != SimType::Unknown
}

pub fn command_to_sim_type(cmd: &str) -> SimType {
    let lower = cmd.to_lowercase();
    let cmd = lower.trim_end();
    if cmd == ".op" {
        SimType::Op
    } else if cmd.starts_with(".ac") {
        SimType::Ac
    } else if cmd.starts_with(".dc") {
        SimType::Dc
    } else if cmd.starts_with(".tran") {
        SimType::Tran
    } else if cmd.starts_with(".disto") {
        SimType::Disto
    } else if cmd.starts_with(".noise") {
        SimType::Noise
    } else if cmd.starts_with(".pz") {
        SimType::Pz
    } else if cmd.starts_with(".sens") {
        SimType::Sens
    } else if cmd.starts_with(".sp") {
        SimType::Sp
    } else if cmd.starts_with(".tf") {
        SimType::Tf
    } else if cmd.starts_with("fft") || cmd.contains("\nfft") {
        SimType::Fft
    } else {
        SimType::Unknown
    }
}

pub fn parse_dc_command(cmd: &str) -> Option<(DcParams, DcParams)> {
    if !cmd.to_lowercase().starts_with(".dc") {
        return None;
    }
    let mut tokens = tokens(mid(cmd, 3), " \t").into_iter().peekable();
    let read = |tokens: &mut dyn Iterator<Item = &str>| {
        let mut next = || tokens.next().unwrap_or_default();
        DcParams {
            source: next().to_string(),
            vstart: SpiceValue::parse(next()),
            vend: SpiceValue::parse(next()),
            vincrement: SpiceValue::parse(next()),
        }
    };
    let source1 = read(&mut tokens);
    let source2 = if tokens.peek().is_some() { read(&mut tokens) } else { DcParams::default() };
    Some((source1, source2))
}

pub fn parse_pz_command(cmd: &str) -> Option<PzCommand> {
    if !cmd.to_lowercase().starts_with(".pz") {
        return None;
    }
    let mut pz = PzCommand { transfer_function: "vol".to_string(), poles: true, zeros: true, ..PzCommand::default() };
    let mut tokens = tokens(mid(cmd, 3), " \t").into_iter();
    for field in [&mut pz.input, &mut pz.input_ref, &mut pz.output, &mut pz.output_ref, &mut pz.transfer_function] {
        if let Some(token) = tokens.next() {
            *field = token.to_string();
        }
    }
    if let Some(token) = tokens.next() {
        match token.to_lowercase().as_str() {
            "pol" => pz.zeros = false,
            "zer" => pz.poles = false,
            _ => {}
        }
    }
    Some(pz)
}

pub fn parse_noise_command(cmd: &str) -> Option<NoiseCommand> {
    if !cmd.to_lowercase().starts_with(".noise") {
        return None;
    }
    let cmd = mid(cmd, 6).trim_start();
    if !cmd.to_lowercase().starts_with("v(") {
        return None;
    }
    let cmd = mid(cmd, 2);
    let function = cmd.rfind(')').map_or("", |at| &cmd[..at]);
    let params = cmd.find(')').map_or("", |at| &cmd[at + 1..]);
    let mut noise = NoiseCommand::default();
    let mut func_tokens = tokens(function, " ,\t").into_iter();
    noise.output = func_tokens.next().unwrap_or_default().to_string();
    noise.reference = func_tokens.next().unwrap_or_default().to_string();
    let mut tokens = tokens(params, " \t").into_iter();
    let mut token = tokens.next().unwrap_or_default();
    if !token.is_empty() {
        noise.source = token.to_string();
        token = tokens.next().unwrap_or_default();
    }
    if ["dec", "oct", "lin"].contains(&token.to_lowercase().as_str()) {
        noise.scale = token.to_string();
        token = tokens.next().unwrap_or_default();
    }
    if !token.is_empty() {
        noise.pts = SpiceValue::parse(token);
        token = tokens.next().unwrap_or_default();
    }
    if !token.is_empty() {
        noise.f_start = SpiceValue::parse(token);
        token = tokens.next().unwrap_or_default();
    }
    if !token.is_empty() {
        noise.f_stop = SpiceValue::parse(token);
        token = tokens.next().unwrap_or_default();
    }
    if !token.is_empty() {
        noise.save_all = true;
    }
    Some(noise)
}
