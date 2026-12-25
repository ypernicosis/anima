// Port of KiCad 10.0.8 eeschema/sim/kibis/ibis_parser.h and the checks of eeschema/sim/kibis/ibis_parser.cpp.

use std::collections::BTreeMap;

use crate::sim::{Reporter, Severity};

pub const NAN_NA: f64 = f64::from_bits(0x7FF8_0000_0000_0001);
pub const NAN_INVALID: f64 = f64::from_bits(0x7FF8_0000_0000_0000);

pub const IBIS_MAX_VERSION: f64 = 7.0;
pub const IBIS_MAX_LINE_LENGTH: usize = 2048;

pub fn is_number_na(number: f64) -> bool {
    number.to_bits() == NAN_NA.to_bits()
}

pub fn double_to_string(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_string();
    }
    if number.is_infinite() {
        return if number < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    crate::plot::fmt::exponent(number, 6)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisCorner {
    #[default]
    Typ = 0,
    Min = 1,
    Max = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisMatrixType {
    #[default]
    Undefined,
    Banded,
    Sparse,
    Full,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IbisMatrix {
    pub matrix_type: IbisMatrixType,
    pub rows: i32,
    pub cols: i32,
    pub data: Vec<f64>,
}

impl Default for IbisMatrix {
    fn default() -> IbisMatrix {
        IbisMatrix { matrix_type: IbisMatrixType::Undefined, rows: -1, cols: -1, data: Vec::new() }
    }
}

impl IbisMatrix {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        if self.rows < 1 || self.cols < 1 {
            reporter.report("Dimension of matrices should be >= 1.", Severity::Error);
            return false;
        }
        if self.data.iter().any(|value| value.is_nan()) {
            reporter.report("There are NaN elements in a matrix.", Severity::Error);
            return false;
        }
        true
    }
}

fn fail(status: &mut bool, reporter: &mut Reporter, message: &str, error: &str) {
    if *status {
        reporter.report(message, Severity::Action);
    }
    reporter.report(error, Severity::Error);
    *status = false;
}

#[derive(Debug, Clone, PartialEq)]
pub struct IbisHeader {
    pub ibis_version: f64,
    pub file_revision: f64,
    pub file_name: String,
    pub source: String,
    pub date: String,
    pub notes: String,
    pub disclaimer: String,
    pub copyright: String,
}

impl Default for IbisHeader {
    fn default() -> IbisHeader {
        IbisHeader {
            ibis_version: -1.0,
            file_revision: -1.0,
            file_name: String::new(),
            source: String::new(),
            date: String::new(),
            notes: String::new(),
            disclaimer: String::new(),
            copyright: String::new(),
        }
    }
}

impl IbisHeader {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        let message = "Checking Header...";
        if self.ibis_version == -1.0 {
            fail(&mut status, reporter, message, "Missing [IBIS Ver]");
        }
        if self.ibis_version > IBIS_MAX_VERSION {
            fail(&mut status, reporter, message, "The parser does not handle this IBIS version");
        }
        if self.file_revision == -1.0 {
            fail(&mut status, reporter, message, "Missing [File Rev]");
        }
        if self.file_name.is_empty() {
            fail(&mut status, reporter, message, "Missing [File Name]");
        }
        let bytes = self.file_name.as_bytes();
        let ext = &bytes[bytes.len().saturating_sub(4)..];
        if !matches!(ext, b".ibs" | b".pkg" | b".ebd" | b".ims") {
            fail(&mut status, reporter, message, "Invalid file extension in [File Name]");
        }
        status
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypMinMaxValue {
    pub value: [f64; 3],
}

impl Default for TypMinMaxValue {
    fn default() -> TypMinMaxValue {
        TypMinMaxValue { value: [NAN_NA; 3] }
    }
}

impl TypMinMaxValue {
    pub fn get(&self, corner: IbisCorner) -> f64 {
        self.value[corner as usize]
    }

    pub fn is_na(&self) -> bool {
        is_number_na(self.value[IbisCorner::Typ as usize])
    }

    pub fn check(&self) -> bool {
        self.value.iter().all(|&value| !value.is_nan() || is_number_na(value))
    }

    pub fn add(&mut self, other: &TypMinMaxValue) {
        if other.is_na() {
            return;
        }
        let [typ, min, max] = [IbisCorner::Typ as usize, IbisCorner::Min as usize, IbisCorner::Max as usize];
        self.value[typ] += other.value[typ];
        self.value[min] += if is_number_na(self.value[min]) { other.value[typ] } else { other.value[min] };
        self.value[max] += if is_number_na(self.value[max]) { other.value[typ] } else { other.value[max] };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IbisComponentPackage {
    pub r_pkg: TypMinMaxValue,
    pub l_pkg: TypMinMaxValue,
    pub c_pkg: TypMinMaxValue,
}

impl IbisComponentPackage {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        for (value, error) in [
            (&self.r_pkg, "Missing or invalid R_pkg value."),
            (&self.l_pkg, "Missing or invalid L_pkg value."),
            (&self.c_pkg, "Missing or invalid C_pkg value."),
        ] {
            if !value.check() || value.is_na() {
                reporter.report(error, Severity::Error);
                status = false;
            }
        }
        status
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IbisComponentPin {
    pub pin_name: String,
    pub signal_name: String,
    pub model_name: String,
    pub r_pin: f64,
    pub l_pin: f64,
    pub c_pin: f64,
    pub r_col: i32,
    pub l_col: i32,
    pub c_col: i32,
    pub dummy: bool,
}

impl Default for IbisComponentPin {
    fn default() -> IbisComponentPin {
        IbisComponentPin {
            pin_name: String::new(),
            signal_name: String::new(),
            model_name: String::new(),
            r_pin: NAN_NA,
            l_pin: NAN_NA,
            c_pin: NAN_NA,
            r_col: 0,
            l_col: 0,
            c_col: 0,
            dummy: false,
        }
    }
}

impl IbisComponentPin {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        if self.dummy {
            return status;
        }
        let message = format!("Checking pin {}", self.pin_name);
        if self.pin_name.is_empty() {
            fail(&mut status, reporter, &message, "Pin name cannot be empty.");
        }
        if self.signal_name.is_empty() {
            fail(&mut status, reporter, &message, "Signal name cannot be empty.");
        }
        if self.model_name.is_empty() {
            fail(&mut status, reporter, &message, "Model name cannot be empty.");
        }
        for (value, error) in [(self.r_pin, "Rpin is not valid."), (self.l_pin, "Lpin is not valid."), (self.c_pin, "Cpin is not valid.")] {
            if value.is_nan() && !is_number_na(value) {
                fail(&mut status, reporter, &message, error);
            }
        }
        status
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisComponentPinMapping {
    pub pin_name: String,
    pub pd_ref: String,
    pub pu_ref: String,
    pub gnd_clamp_ref: String,
    pub power_clamp_ref: String,
    pub ext_ref: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IbisDiffPinEntry {
    pub pin_a: String,
    pub pin_b: String,
    pub vdiff: f64,
    pub tdelay: TypMinMaxValue,
}

impl Default for IbisDiffPinEntry {
    fn default() -> IbisDiffPinEntry {
        IbisDiffPinEntry { pin_a: String::new(), pin_b: String::new(), vdiff: 0.2, tdelay: TypMinMaxValue::default() }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisComponentSeriesPinMapping {
    pub pin1: String,
    pub pin2: String,
    pub model_name: String,
    pub function_table_group: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisComponent {
    pub name: String,
    pub manufacturer: String,
    pub package: IbisComponentPackage,
    pub pins: Vec<IbisComponentPin>,
    pub pin_mappings: Vec<IbisComponentPinMapping>,
    pub package_model: String,
    pub bus_label: String,
    pub die_supply_pads: String,
    pub diff_pin: Vec<IbisDiffPinEntry>,
    pub series_pin_mappings: Vec<IbisComponentSeriesPinMapping>,
}

impl IbisComponent {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        let message = format!("Checking component {}", self.name);
        if self.name.is_empty() {
            fail(&mut status, reporter, &message, "Component: name cannot be empty.");
        }
        if self.manufacturer.is_empty() {
            fail(&mut status, reporter, &message, "Component: manufacturer cannot be empty.");
        }
        if !self.package.check(reporter) {
            fail(&mut status, reporter, &message, "Component: invalid package.");
        }
        if self.pins.is_empty() {
            fail(&mut status, reporter, &message, "Component: no pin");
        }
        for pin in &self.pins {
            status &= pin.check(reporter);
        }
        status
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisModelSelectorEntry {
    pub model_name: String,
    pub model_description: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisModelSelector {
    pub name: String,
    pub models: Vec<IbisModelSelectorEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IvTableEntry {
    pub v: f64,
    pub i: TypMinMaxValue,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IvTable {
    pub entries: Vec<IvTableEntry>,
}

impl IvTable {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        for entry in &self.entries {
            if entry.v.is_nan() {
                reporter.report("There is an invalid voltage in an IV table", Severity::Error);
                return false;
            }
            if !entry.i.check() {
                reporter.report("There is an invalid current in an IV table", Severity::Error);
                return false;
            }
        }
        true
    }

    pub fn spice(&self, n: i32, port1: &str, port2: &str, negate_i: bool, model_name: &str, corner: IbisCorner) -> String {
        if self.entries.is_empty() {
            return String::new();
        }
        let (first, second) = if negate_i { (port2, port1) } else { (port1, port2) };
        let mut result = format!("a{n} %vd({port1} {port2}) %id({first} {second}) {model_name}\n\n.model {model_name} pwl(\n+ x_array=[");
        let kept = || self.entries.iter().filter(|entry| !is_number_na(entry.i.get(corner)));
        for entry in kept() {
            result += &double_to_string(entry.v);
            result += "\n+";
        }
        result += "]\n+ y_array=[";
        for entry in kept() {
            result += &double_to_string(entry.i.get(corner));
            result += "\n+";
        }
        result += "]\n+ input_domain=0.05 fraction=TRUE)\n\n";
        result
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VtTableEntry {
    pub t: f64,
    pub v: TypMinMaxValue,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VtTable {
    pub entries: Vec<VtTableEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisModelType {
    #[default]
    Undefined,
    InputStd,
    Output,
    Io,
    ThreeState,
    OpenDrain,
    IoOpenDrain,
    OpenSink,
    IoOpenSink,
    OpenSource,
    IoOpenSource,
    InputEcl,
    OutputEcl,
    IoEcl,
    ThreeStateEcl,
    Terminator,
    Series,
    SeriesSwitch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisModelEnable {
    #[default]
    Undefined,
    ActiveHigh,
    ActiveLow,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dvdt {
    pub dv: f64,
    pub dt: f64,
}

impl Default for Dvdt {
    fn default() -> Dvdt {
        Dvdt { dv: 1.0, dt: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DvdtTypMinMax {
    pub value: [Dvdt; 3],
}

impl DvdtTypMinMax {
    pub fn get(&self, corner: IbisCorner) -> Dvdt {
        self.value[corner as usize]
    }

    pub fn check(&self) -> bool {
        let (typ, min) = (self.value[IbisCorner::Typ as usize], self.value[IbisCorner::Min as usize]);
        let invalid = |value: f64| value.is_nan() && !is_number_na(value);
        !(typ.dv.is_nan() || typ.dt.is_nan() || invalid(min.dv) || invalid(min.dt))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IbisRamp {
    pub falling: DvdtTypMinMax,
    pub rising: DvdtTypMinMax,
    pub r_load: f64,
}

impl Default for IbisRamp {
    fn default() -> IbisRamp {
        IbisRamp { falling: DvdtTypMinMax::default(), rising: DvdtTypMinMax::default(), r_load: 50.0 }
    }
}

impl IbisRamp {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        if self.r_load.is_nan() {
            status = false;
            reporter.report("Invalid R_load.", Severity::Error);
        }
        if !self.falling.check() {
            reporter.report("Invalid falling dV/dt.", Severity::Error);
            status = false;
        }
        if !self.rising.check() {
            reporter.report("Invalid rising dV/dt.", Severity::Error);
            status = false;
        }
        status
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisWaveformType {
    #[default]
    Rising,
    Falling,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisWaveform {
    pub table: VtTable,
    pub waveform_type: IbisWaveformType,
    pub r_dut: f64,
    pub c_dut: f64,
    pub l_dut: f64,
    pub r_fixture: f64,
    pub c_fixture: f64,
    pub l_fixture: f64,
    pub v_fixture: f64,
    pub v_fixture_min: f64,
    pub v_fixture_max: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisModelPolarity {
    #[default]
    Undefined,
    Inverting,
    NonInverting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IbisSubmodelMode {
    All,
    Driving,
    NonDriving,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IbisAddedSubmodel {
    pub name: String,
    pub mode: IbisSubmodelMode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IbisModel {
    pub name: String,
    pub model_type: IbisModelType,
    pub vinl: f64,
    pub vinh: f64,
    pub vref: f64,
    pub rref: f64,
    pub cref: f64,
    pub vmeas: f64,
    pub enable: IbisModelEnable,
    pub polarity: IbisModelPolarity,
    pub c_comp: TypMinMaxValue,
    pub c_comp_gnd_clamp: TypMinMaxValue,
    pub c_comp_power_clamp: TypMinMaxValue,
    pub c_comp_pullup: TypMinMaxValue,
    pub c_comp_pulldown: TypMinMaxValue,
    pub voltage_range: TypMinMaxValue,
    pub temperature_range: TypMinMaxValue,
    pub pullup_reference: TypMinMaxValue,
    pub pulldown_reference: TypMinMaxValue,
    pub gnd_clamp_reference: TypMinMaxValue,
    pub power_clamp_reference: TypMinMaxValue,
    pub rgnd: TypMinMaxValue,
    pub rpower: TypMinMaxValue,
    pub rac: TypMinMaxValue,
    pub cac: TypMinMaxValue,
    pub gnd_clamp: IvTable,
    pub power_clamp: IvTable,
    pub pullup: IvTable,
    pub pulldown: IvTable,
    pub isso_pu: IvTable,
    pub isso_pd: IvTable,
    pub composite_current: IvTable,
    pub rising_waveforms: Vec<IbisWaveform>,
    pub falling_waveforms: Vec<IbisWaveform>,
    pub ramp: IbisRamp,
    pub submodels: Vec<IbisAddedSubmodel>,
}

impl Default for IbisModel {
    fn default() -> IbisModel {
        IbisModel {
            name: String::new(),
            model_type: IbisModelType::Undefined,
            vinl: 0.8,
            vinh: 2.0,
            vref: 0.0,
            rref: 0.0,
            cref: 0.0,
            vmeas: 0.0,
            enable: IbisModelEnable::Undefined,
            polarity: IbisModelPolarity::Undefined,
            c_comp: TypMinMaxValue::default(),
            c_comp_gnd_clamp: TypMinMaxValue::default(),
            c_comp_power_clamp: TypMinMaxValue::default(),
            c_comp_pullup: TypMinMaxValue::default(),
            c_comp_pulldown: TypMinMaxValue::default(),
            voltage_range: TypMinMaxValue::default(),
            temperature_range: TypMinMaxValue::default(),
            pullup_reference: TypMinMaxValue::default(),
            pulldown_reference: TypMinMaxValue::default(),
            gnd_clamp_reference: TypMinMaxValue::default(),
            power_clamp_reference: TypMinMaxValue::default(),
            rgnd: TypMinMaxValue::default(),
            rpower: TypMinMaxValue::default(),
            rac: TypMinMaxValue::default(),
            cac: TypMinMaxValue::default(),
            gnd_clamp: IvTable::default(),
            power_clamp: IvTable::default(),
            pullup: IvTable::default(),
            pulldown: IvTable::default(),
            isso_pu: IvTable::default(),
            isso_pd: IvTable::default(),
            composite_current: IvTable::default(),
            rising_waveforms: Vec::new(),
            falling_waveforms: Vec::new(),
            ramp: IbisRamp::default(),
            submodels: Vec::new(),
        }
    }
}

impl IbisModel {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        if self.name.is_empty() {
            reporter.report("Model name cannot be empty", Severity::Error);
            status = false;
        }
        let message = format!("Checking model {}", self.name);
        if self.model_type == IbisModelType::Undefined {
            fail(&mut status, reporter, &message, "Undefined model type.");
        }
        for (value, error) in [
            (self.vinh, "Invalid Vinh value."),
            (self.vinl, "Invalid Vinl value."),
            (self.rref, "Invalid R_ref value."),
            (self.cref, "Invalid C_ref value."),
            (self.vref, "Invalid V_ref value."),
            (self.vmeas, "Invalid V_meas value."),
        ] {
            if value.is_nan() && !is_number_na(value) {
                fail(&mut status, reporter, &message, error);
            }
        }
        for (value, error) in [
            (&self.c_comp, "Missing or invalid C_comp value."),
            (&self.c_comp_gnd_clamp, "Missing or invalid C_comp_gnd_clamp value."),
            (&self.c_comp_power_clamp, "Missing or invalid C_comp_power_clamp value."),
            (&self.c_comp_pullup, "Missing or invalid C_comp_pullup value."),
            (&self.c_comp_pulldown, "Missing or invalid C_comp_pulldown value."),
        ] {
            if !value.check() {
                fail(&mut status, reporter, &message, error);
            }
        }
        if self.c_comp.is_na()
            && self.c_comp_gnd_clamp.is_na()
            && self.c_comp_power_clamp.is_na()
            && self.c_comp_pullup.is_na()
            && self.c_comp_pulldown.is_na()
        {
            fail(&mut status, reporter, &message, "No C_comp values are available.");
        }
        if !self.temperature_range.check() || self.temperature_range.is_na() {
            fail(&mut status, reporter, &message, "Missing or invalid Temperature Range value.");
        }
        for (value, error) in [
            (&self.voltage_range, "Missing or invalid Voltage Range value."),
            (&self.pullup_reference, "Missing or invalid Pullup Reference value."),
            (&self.pulldown_reference, "Missing or invalid Pulldown Reference value."),
            (&self.gnd_clamp_reference, "Missing or invalid GND Clamp Reference value."),
            (&self.power_clamp_reference, "Missing or invalid POWER Clamp Reference value."),
        ] {
            if !value.check() {
                fail(&mut status, reporter, &message, error);
            }
        }
        if self.voltage_range.is_na()
            && (self.pullup_reference.is_na()
                || self.pulldown_reference.is_na()
                || self.gnd_clamp_reference.is_na()
                || self.power_clamp_reference.is_na())
        {
            fail(&mut status, reporter, &message, "Voltage Range or Reference is missing.");
        }
        for (table, error) in [
            (&self.pulldown, "Invalid Pulldown table."),
            (&self.pullup, "Invalid Pullup table."),
            (&self.isso_pd, "Invalid ISSO_PD table."),
            (&self.isso_pu, "Invalid ISSO_PU table."),
            (&self.composite_current, "Invalid Composite Current table."),
            (&self.power_clamp, "Invalid POWER Clamp table."),
            (&self.gnd_clamp, "Invalid GND Clamp table."),
        ] {
            if !table.check(reporter) {
                reporter.report(error, Severity::Error);
                status = false;
            }
        }
        if !matches!(
            self.model_type,
            IbisModelType::InputEcl | IbisModelType::InputStd | IbisModelType::Terminator | IbisModelType::Series | IbisModelType::SeriesSwitch
        ) && !self.ramp.check(reporter)
        {
            reporter.report("Invalid Ramp specification.", Severity::Error);
        }
        status
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IbisSubmodelType {
    #[default]
    Undefined,
    DynamicClamp,
    BusHold,
    FallBack,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisSubmodel {
    pub name: String,
    pub submodel_type: IbisSubmodelType,
    pub v_trigger_r: TypMinMaxValue,
    pub v_trigger_f: TypMinMaxValue,
    pub off_delay: TypMinMaxValue,
    pub pullup: IvTable,
    pub pulldown: IvTable,
    pub gnd_clamp: IvTable,
    pub power_clamp: IvTable,
    pub gnd_pulse: IvTable,
    pub power_pulse: IvTable,
    pub ramp: IbisRamp,
    pub rising_waveforms: Vec<IbisWaveform>,
    pub falling_waveforms: Vec<IbisWaveform>,
}

impl IbisSubmodel {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        if self.name.is_empty() {
            reporter.report("Submodel name cannot be empty.", Severity::Error);
            status = false;
        }
        let message = format!("Checking submodel {}", self.name);
        if self.submodel_type == IbisSubmodelType::Undefined {
            fail(&mut status, reporter, &message, "The submodel has no type.");
        }
        for (value, error) in [
            (&self.v_trigger_r, "Missing or invalid V_trigger_r value."),
            (&self.v_trigger_f, "Missing or invalid V_trigger_f value."),
            (&self.off_delay, "Missing or invalid Off_delay value."),
        ] {
            if !value.check() {
                fail(&mut status, reporter, &message, error);
            }
        }
        for (table, error) in [
            (&self.pullup, "Invalid Pullup table."),
            (&self.pulldown, "Invalid Pulldown table."),
            (&self.gnd_clamp, "Invalid GND Clamp table."),
            (&self.power_clamp, "Invalid POWER Clamp table."),
            (&self.gnd_pulse, "Invalid GND Pulse table."),
            (&self.power_pulse, "Invalid POWER Pulse table."),
        ] {
            if !table.check(reporter) {
                reporter.report(error, Severity::Error);
                status = false;
            }
        }
        if !self.ramp.check(reporter) {
            reporter.report("Invalid Ramp specification.", Severity::Error);
            status = false;
        }
        match self.submodel_type {
            IbisSubmodelType::DynamicClamp => {
                if !self.v_trigger_r.is_na() || !self.v_trigger_f.is_na() {
                    reporter.report("Triggered mode dynamic clamp submodels are not yet supported.", Severity::Error);
                    status = false;
                }
            }
            IbisSubmodelType::BusHold => {
                reporter.report("Bus Hold submodels are not yet supported.", Severity::Error);
                status = false;
            }
            IbisSubmodelType::FallBack => {
                reporter.report("Fall Back submodels are not yet supported.", Severity::Error);
                status = false;
            }
            IbisSubmodelType::Undefined => return false,
        }
        status
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisPackageModel {
    pub name: String,
    pub manufacturer: String,
    pub oem: String,
    pub description: String,
    pub number_of_pins: i32,
    pub pins: BTreeMap<String, i32>,
    pub resistance_matrix: IbisMatrix,
    pub capacitance_matrix: IbisMatrix,
    pub inductance_matrix: IbisMatrix,
}

impl IbisPackageModel {
    pub fn check(&self, reporter: &mut Reporter) -> bool {
        let mut status = true;
        if self.name.is_empty() {
            reporter.report("Package model name cannot be empty.", Severity::Error);
            status = false;
        }
        let message = format!("Checking package model {}", self.name);
        if self.manufacturer.is_empty() {
            fail(&mut status, reporter, &message, "Manufacturer cannot be empty.");
        }
        if self.oem.is_empty() {
            fail(&mut status, reporter, &message, "OEM cannot be empty.");
        }
        if self.number_of_pins < 0 {
            fail(&mut status, reporter, &message, "Negative number of pins.");
        }
        if self.pins.len() as i64 != i64::from(self.number_of_pins) {
            fail(&mut status, reporter, &message, "Number of pins does not match [Pin Numbers] size.");
        }
        if !self.resistance_matrix.check(reporter) {
            fail(&mut status, reporter, &message, "Resistance matrix is incorrect.");
        }
        for (matrix, undefined, incorrect) in [
            (&self.capacitance_matrix, "Capacitance matrix is undefined.", "Capacitance matrix is incorrect."),
            (&self.inductance_matrix, "Inductance matrix is undefined.", "Inductance matrix is incorrect."),
        ] {
            if matrix.matrix_type == IbisMatrixType::Undefined {
                fail(&mut status, reporter, &message, undefined);
            }
            if !matrix.check(reporter) {
                fail(&mut status, reporter, &message, incorrect);
            }
        }
        status
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IbisFile {
    pub header: IbisHeader,
    pub components: Vec<IbisComponent>,
    pub model_selectors: Vec<IbisModelSelector>,
    pub models: Vec<IbisModel>,
    pub package_models: Vec<IbisPackageModel>,
    pub submodels: BTreeMap<String, IbisSubmodel>,
}
