use std::sync::LazyLock;

use regex::Regex;

use crate::sch::lib_symbol::PinType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartClass {
    Passive,
    Transistor,
    Regulator,
    Integrated,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern is valid")
}

static GROUND: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(GND|AGND|DGND|PGND|SGND|VSS|VSSA|VSSD|VSSIO|GNDA|GNDD)[A-Z0-9_]{0,6}$"));
static SUPPLY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(\+?\d+V\d*|V(CC|DD|EE|BAT|IN|DDA|DDIO|CCIO|CCA|CCD|M|PP|S)[A-Z0-9_]{0,6}[+-]?|[ADP]V(CC|DD|IN)[0-9_]{0,4}|IOVDD[0-9]{0,2}|V[+-]|VREF\+|PVIN[0-9]?)$")
});
static NOT_CONNECTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(NC|N\.C\.?|DNC)[0-9_]{0,3}$"));
static SUPPLY_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"V(DD|CC|BUS)|(^|_)VIN[0-9]*($|_)|^VREG_IN$"));
static SUPPLY_SIGNAL: LazyLock<Regex> = LazyLock::new(|| pattern(r"_(EN|SEL|OK|SENSE|DET|FB|ADJ|PG|GOOD)$"));
static SUPPLY_OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"VOUT[0-9]?$|(^|_)VO[0-9]?$"));
static REGULATOR_OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(VOUT|OUT|VO)[0-9]?$"));
static PORT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(P[A-K][0-9]{1,2}|GPIO_?[0-9]{1,3}|IO[0-9]{1,3}|IO_[A-Z0-9]+|D[0-9]{1,2})([-_/( ].*)?$"));
static AMPLIFIER_INPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([0-9]?IN[0-9]?[+-]|[+-]IN[0-9]?)$"));
static AMPLIFIER_OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([0-9]OUT|OUT[0-9A-D]?)$"));

fn plain_name(name: &str) -> String {
    name.replace("~{", "").replace(['{', '}', '#', '~'], "").trim().to_ascii_uppercase()
}

pub fn is_exposed_pad(name: &str) -> bool {
    matches!(plain_name(name).as_str(), "EP" | "EPAD" | "PAD" | "THERMAL" | "THERMALPAD")
}

pub fn source_type(code: &str) -> Option<PinType> {
    match code {
        "1" => Some(PinType::Input),
        "2" => Some(PinType::Output),
        "3" => Some(PinType::Bidi),
        "4" => Some(PinType::PowerIn),
        _ => None,
    }
}

pub fn is_supply(name: &str) -> bool {
    let name = plain_name(name);
    let first = name.split('/').next().unwrap_or(&name).trim();
    GROUND.is_match(first) || SUPPLY.is_match(first)
}

pub fn is_ground(name: &str) -> bool {
    let name = plain_name(name);
    GROUND.is_match(name.split('/').next().unwrap_or(&name).trim())
}

pub fn electrical_type(class: PartClass, name: &str, source_code: &str) -> PinType {
    let name = plain_name(name);
    match class {
        PartClass::Passive => return PinType::Passive,
        PartClass::Transistor => return if matches!(name.as_str(), "G" | "B" | "GATE" | "BASE") { PinType::Input } else { PinType::Passive },
        PartClass::Regulator | PartClass::Integrated => {}
    }
    if NOT_CONNECTED.is_match(&name) {
        return PinType::Nc;
    }
    if class == PartClass::Regulator && REGULATOR_OUTPUT.is_match(&name) {
        return PinType::PowerOut;
    }
    let first = name.split('/').next().unwrap_or(&name).trim();
    if matches!(source_code, "0" | "2" | "3" | "4") && SUPPLY_OUTPUT.is_match(first) {
        return PinType::PowerOut;
    }
    let supply_word = !matches!(source_code, "1" | "2") && SUPPLY_WORD.is_match(first);
    let power_name = GROUND.is_match(first) || ((SUPPLY.is_match(first) || supply_word) && !SUPPLY_SIGNAL.is_match(first));
    match source_code {
        "1" => return if power_name { PinType::PowerIn } else { PinType::Input },
        "2" => return PinType::Output,
        "3" => return if power_name { PinType::PowerIn } else { PinType::Bidi },
        "4" => return PinType::PowerIn,
        _ => {}
    }
    if power_name {
        PinType::PowerIn
    } else if PORT.is_match(&name) {
        PinType::Bidi
    } else if AMPLIFIER_INPUT.is_match(&name) {
        PinType::Input
    } else if AMPLIFIER_OUTPUT.is_match(&name) {
        PinType::Output
    } else if is_exposed_pad(&name) {
        PinType::Passive
    } else {
        PinType::Unspecified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_decide_the_type_only_where_they_are_certain() {
        let kind = |name: &str| electrical_type(PartClass::Integrated, name, "0");
        for name in ["GND", "VSS", "VDDA", "VBAT", "+3V3", "AVDD", "V+", "VSSA/VREF-"] {
            assert_eq!(kind(name), PinType::PowerIn, "{name}");
        }
        assert_eq!(kind("PG10-NRST"), PinType::Bidi);
        assert_eq!(kind("PF0-OSC_IN"), PinType::Bidi);
        assert_eq!(kind("IO_L1P_T0_34"), PinType::Bidi);
        assert_eq!(kind("VCC+"), PinType::PowerIn);
        assert_eq!(kind("VCC-"), PinType::PowerIn);
        assert_eq!(kind("IN1-"), PinType::Input);
        assert_eq!(kind("OUT1"), PinType::Output);
        assert_eq!(kind("NC"), PinType::Nc);
        assert_eq!(kind("SWDIO"), PinType::Unspecified);
        assert_eq!(kind("VREFB"), PinType::Unspecified);
        assert_eq!(electrical_type(PartClass::Passive, "VCC", "4"), PinType::Passive);
        assert_eq!(electrical_type(PartClass::Transistor, "G", "0"), PinType::Input);
        assert_eq!(electrical_type(PartClass::Regulator, "VOUT", "4"), PinType::PowerOut);
        let wired = |name: &str, code: &str| electrical_type(PartClass::Integrated, name, code);
        for name in ["ADC_AVDD", "USB_VDD", "VREG_IN", "USB_VBUS"] {
            assert_eq!(wired(name, "3"), PinType::PowerIn, "{name}");
        }
        assert_eq!(wired("VREG_VOUT", "3"), PinType::PowerOut);
        assert_eq!(wired("VDD_EN", "3"), PinType::Bidi);
        assert_eq!(electrical_type(PartClass::Integrated, "OUT", "4"), PinType::PowerIn);
    }
}
