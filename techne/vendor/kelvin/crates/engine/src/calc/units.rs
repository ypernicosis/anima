// Port of KiCad 10.0.8 pcb_calculator/units_scales.h and pcb_calculator/widgets/unit_selector.cpp.

use std::f64::consts::PI;

pub const UNIT_KM: f64 = 1e3;
pub const UNIT_M: f64 = 1.0;
pub const UNIT_CM: f64 = 1e-2;
pub const UNIT_MM: f64 = 1e-3;
pub const UNIT_MICRON: f64 = 1e-6;
pub const UNIT_INCH: f64 = 1e-2 * 2.54;
pub const UNIT_MIL: f64 = 1e-5 * 2.54;
pub const UNIT_FEET: f64 = 0.3048;
pub const UNIT_OZSQFT: f64 = 34.40 * UNIT_MICRON;

pub const UNIT_GHZ: f64 = 1e9;
pub const UNIT_MHZ: f64 = 1e6;
pub const UNIT_KHZ: f64 = 1e3;

pub const UNIT_DEGREE: f64 = PI / 180.0;
pub const UNIT_RADIAN: f64 = 1.0;

pub const UNIT_OHM: f64 = 1.0;
pub const UNIT_KOHM: f64 = 1e3;

pub const UNIT_OHM_PER_METER: f64 = 1.0;
pub const UNIT_OHM_PER_KILOMETER: f64 = 1e-3;
pub const UNIT_OHM_PER_FEET: f64 = 3.28084;
pub const UNIT_OHM_PER_1000FEET: f64 = 3.28084e-3;

pub const UNIT_MILLIVOLT: f64 = 1e3;
pub const UNIT_VOLT: f64 = 1.0;

pub const UNIT_MILLIWATT: f64 = 1e3;
pub const UNIT_WATT: f64 = 1.0;

pub const UNIT_METER_PER_SECOND: f64 = 1.0;
pub const UNIT_KILOMETER_PER_HOUR: f64 = 1.0 / 3.6;
pub const UNIT_FEET_PER_SECOND: f64 = 0.3048;
pub const UNIT_MILES_PER_HOUR: f64 = 1609.34;

pub const UNIT_NSECOND: f64 = 1e-9;
pub const UNIT_PSECOND: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthUnit {
    Mm,
    Um,
    Cm,
    Mil,
    Inch,
}

impl LengthUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::Mm => UNIT_MM,
            Self::Um => UNIT_MICRON,
            Self::Cm => UNIT_CM,
            Self::Mil => UNIT_MIL,
            Self::Inch => UNIT_INCH,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThicknessUnit {
    Mm,
    Um,
    Cm,
    Mil,
    Inch,
    OzPerSqFt,
}

impl ThicknessUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::Mm => UNIT_MM,
            Self::Um => UNIT_MICRON,
            Self::Cm => UNIT_CM,
            Self::Mil => UNIT_MIL,
            Self::Inch => UNIT_INCH,
            Self::OzPerSqFt => UNIT_OZSQFT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrequencyUnit {
    GHz,
    MHz,
    KHz,
    Hz,
}

impl FrequencyUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::GHz => UNIT_GHZ,
            Self::MHz => UNIT_MHZ,
            Self::KHz => UNIT_KHZ,
            Self::Hz => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngleUnit {
    Radian,
    Degree,
}

impl AngleUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::Radian => UNIT_RADIAN,
            Self::Degree => UNIT_DEGREE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResistorUnit {
    Ohm,
    KOhm,
}

impl ResistorUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::Ohm => UNIT_OHM,
            Self::KOhm => UNIT_KOHM,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinearResistanceUnit {
    OhmPerMeter,
    OhmPerKilometer,
    OhmPerFoot,
    OhmPerThousandFeet,
}

impl LinearResistanceUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::OhmPerMeter => UNIT_OHM_PER_METER,
            Self::OhmPerKilometer => UNIT_OHM_PER_KILOMETER,
            Self::OhmPerFoot => UNIT_OHM_PER_FEET,
            Self::OhmPerThousandFeet => UNIT_OHM_PER_1000FEET,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableLengthUnit {
    Cm,
    M,
    Km,
    Inch,
    Feet,
}

impl CableLengthUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::Cm => UNIT_CM,
            Self::M => UNIT_M,
            Self::Km => UNIT_KM,
            Self::Inch => UNIT_INCH,
            Self::Feet => UNIT_FEET,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoltageUnit {
    MilliVolt,
    Volt,
}

impl VoltageUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::MilliVolt => UNIT_MILLIVOLT,
            Self::Volt => UNIT_VOLT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerUnit {
    MilliWatt,
    Watt,
}

impl PowerUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::MilliWatt => UNIT_MILLIWATT,
            Self::Watt => UNIT_WATT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedUnit {
    MeterPerSecond,
    FeetPerSecond,
    KilometerPerHour,
    MilesPerHour,
}

impl SpeedUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::MeterPerSecond => UNIT_METER_PER_SECOND,
            Self::FeetPerSecond => UNIT_FEET_PER_SECOND,
            Self::KilometerPerHour => UNIT_KILOMETER_PER_HOUR,
            Self::MilesPerHour => UNIT_MILES_PER_HOUR,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeUnit {
    NanoSecond,
    PicoSecond,
}

impl TimeUnit {
    pub fn scale(self) -> f64 {
        match self {
            Self::NanoSecond => UNIT_NSECOND,
            Self::PicoSecond => UNIT_PSECOND,
        }
    }
}
