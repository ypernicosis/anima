// Port of KiCad 10.0.8 include/text_eval/text_eval_units.h (text_eval_units::UnitRegistry).

use crate::libeval::units::EdaUnits;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    PsPerMm,
    PsPerCm,
    PsPerIn,
    Thou,
    Deg,
    Mm,
    Cm,
    Inch,
    Mil,
    Um,
    Ps,
    Fs,
    InchQuote,
    DegreeSymbol,
}

const UNIT_TABLE: [(Unit, &str, f64); 14] = [
    (Unit::PsPerMm, "ps/mm", 1.0),
    (Unit::PsPerCm, "ps/cm", 1.0),
    (Unit::PsPerIn, "ps/in", 1.0),
    (Unit::Thou, "thou", 25.4 / 1000.0),
    (Unit::Deg, "deg", 1.0),
    (Unit::Mm, "mm", 1.0),
    (Unit::Cm, "cm", 10.0),
    (Unit::Inch, "in", 25.4),
    (Unit::Mil, "mil", 25.4 / 1000.0),
    (Unit::Um, "um", 1.0 / 1000.0),
    (Unit::Ps, "ps", 1.0),
    (Unit::Fs, "fs", 1.0),
    (Unit::InchQuote, "\"", 25.4),
    (Unit::DegreeSymbol, "°", 1.0),
];

pub fn parse_unit(text: &str) -> Option<Unit> {
    UNIT_TABLE.iter().find(|(_, name, _)| *name == text).map(|(unit, _, _)| *unit)
}

pub fn all_unit_strings() -> impl Iterator<Item = &'static str> {
    UNIT_TABLE.iter().map(|(_, name, _)| *name)
}

fn conversion_factor(from: Unit, to: Unit) -> f64 {
    if from == to {
        return 1.0;
    }
    let mut from_to_mm = 1.0;
    let mut to_from_mm = 1.0;
    for (unit, _, to_mm) in UNIT_TABLE {
        if unit == from {
            from_to_mm = to_mm;
        } else if unit == to {
            to_from_mm = 1.0 / to_mm;
        }
    }
    from_to_mm * to_from_mm
}

fn from_eda_units(units: EdaUnits) -> Unit {
    match units {
        EdaUnits::Mm => Unit::Mm,
        EdaUnits::Cm => Unit::Cm,
        EdaUnits::Mils => Unit::Mil,
        EdaUnits::Inch => Unit::Inch,
        EdaUnits::Degrees => Unit::Deg,
        EdaUnits::Fs => Unit::Fs,
        EdaUnits::Ps => Unit::Ps,
        EdaUnits::PsPerInch => Unit::PsPerIn,
        EdaUnits::PsPerCm => Unit::PsPerCm,
        EdaUnits::PsPerMm => Unit::PsPerMm,
        EdaUnits::Um => Unit::Um,
        EdaUnits::Unscaled | EdaUnits::Percent => Unit::Mm,
    }
}

pub fn convert_to_eda_units(value: f64, unit: &str, target: EdaUnits) -> f64 {
    match parse_unit(unit) {
        None => value,
        Some(from) => value * conversion_factor(from, from_eda_units(target)),
    }
}
