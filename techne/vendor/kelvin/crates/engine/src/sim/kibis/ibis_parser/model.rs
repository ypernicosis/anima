// Port of KiCad 10.0.8 eeschema/sim/kibis/ibis_parser.cpp (the model, submodel, table and waveform readers).

use super::*;

type ModelValue = fn(&mut IbisModel) -> &mut TypMinMaxValue;

type WaveformValue = fn(&mut IbisWaveform) -> &mut f64;

impl IbisParser<'_> {
    pub(super) fn parse_dvdt(&mut self, dest: &mut Dvdt, text: &str) -> bool {
        if text == "NA" {
            dest.dv = NAN_NA;
            dest.dt = NAN_NA;
            return true;
        }
        let bytes = text.as_bytes();
        let mut i = 1;
        while i < bytes.len() && bytes[i] != b'/' {
            i += 1;
        }
        let mut status = true;
        if bytes.get(i) == Some(&b'/') {
            let (first, second) = (&text[..i], &text[i + 1..]);
            if !self.parse_double(&mut dest.dv, first) || !self.parse_double(&mut dest.dt, second) {
                status = false;
            }
        }
        status
    }

    pub(super) fn read_dvdt(&mut self, dest: &mut Dvdt) -> bool {
        match self.read_word() {
            Some(word) => {
                if !self.parse_dvdt(dest, &word) {
                    self.report(&format!("{word} is not a valid dV/dt value."), Severity::Warning);
                    return false;
                }
                true
            }
            None => {
                self.report("A dV/dt value is missing.", Severity::Warning);
                false
            }
        }
    }

    pub(super) fn read_ramp_dvdt(&mut self, dest: &mut DvdtTypMinMax) -> bool {
        let mut status = true;
        for corner in [IbisCorner::Typ, IbisCorner::Min, IbisCorner::Max] {
            status &= self.read_dvdt(&mut dest.value[corner as usize]);
        }
        status
    }

    pub(super) fn ramp_mut(&mut self) -> &mut IbisRamp {
        match self.context {
            IbisParserContext::Model => &mut self.ibis_file.models[self.current_model.expect("a model")].ramp,
            IbisParserContext::Submodel => {
                let name = self.current_submodel.as_ref().expect("a submodel");
                &mut self.ibis_file.submodels.get_mut(name).expect("the current submodel").ramp
            }
            _ => unreachable!("a ramp is read in a model or a submodel"),
        }
    }

    pub(super) fn read_ramp(&mut self) -> bool {
        self.continue_ = IbisParserContinue::Ramp;
        let mut ramp = *self.ramp_mut();
        let mut status = true;
        if !self.read_numeric_subparam("R_load", &mut ramp.r_load)
            && let Some(word) = self.read_word()
        {
            if word == "dV/dt_r" {
                status &= self.read_ramp_dvdt(&mut ramp.rising);
            } else if word == "dV/dt_f" {
                status &= self.read_ramp_dvdt(&mut ramp.falling);
            } else {
                self.report("Invalid ramp data", Severity::Error);
                status = false;
            }
        }
        *self.ramp_mut() = ramp;
        status
    }

    pub(super) fn read_add_submodel(&mut self) -> bool {
        self.continue_ = IbisParserContinue::AddSubmodel;
        self.skip_whitespaces();
        if self.line_index < self.line_length {
            let Some(name) = self.read_word() else {
                self.report("The submodel name is missing.", Severity::Info);
                return false;
            };
            let Some(word) = self.read_word() else {
                self.report("The submodel mode is missing.", Severity::Info);
                return false;
            };
            let mode = match word.as_str() {
                "All" => IbisSubmodelMode::All,
                "Driving" => IbisSubmodelMode::Driving,
                "Non-Driving" => IbisSubmodelMode::NonDriving,
                _ => {
                    self.report(&format!("{word} is not a recognised submodel mode."), Severity::Warning);
                    return false;
                }
            };
            let model = self.current_model.expect("a model");
            self.ibis_file.models[model].submodels.push(IbisAddedSubmodel { name, mode });
        }
        true
    }

    pub(super) fn parse_model(&mut self, keyword: &str) -> bool {
        let model = self.current_model.expect("a model");
        let owner = Owner::Model(model);
        let value_of = |name: &str| -> Option<ModelValue> {
            let fields: [(&str, ModelValue); 10] = [
                ("Voltage_Range", |m| &mut m.voltage_range),
                ("Temperature_Range", |m| &mut m.temperature_range),
                ("Pullup_Reference", |m| &mut m.pullup_reference),
                ("Pulldown_Reference", |m| &mut m.pulldown_reference),
                ("POWER_Clamp_Reference", |m| &mut m.power_clamp_reference),
                ("GND_Clamp_Reference", |m| &mut m.gnd_clamp_reference),
                ("Rac", |m| &mut m.rac),
                ("Cac", |m| &mut m.cac),
                ("Rpower", |m| &mut m.rpower),
                ("Rgnd", |m| &mut m.rgnd),
            ];
            fields.into_iter().find(|(field, _)| compare_ibis_word(name, field)).map(|(_, get)| get)
        };
        let table = [
            ("GND_Clamp", IvTableField::GndClamp),
            ("POWER_Clamp", IvTableField::PowerClamp),
            ("Pulldown", IvTableField::Pulldown),
            ("Pullup", IvTableField::Pullup),
            ("ISSO_PD", IvTableField::IssoPd),
            ("ISSO_PU", IvTableField::IssoPu),
            ("Composite_Current", IvTableField::CompositeCurrent),
        ];
        if compare_ibis_word(keyword, "Voltage_Range") || compare_ibis_word(keyword, "Temperature_Range") {
            let get = value_of(keyword).expect("a model value");
            return self.read_model_value(model, get);
        }
        if let Some((_, field)) = table.iter().find(|(name, _)| compare_ibis_word(keyword, name)) {
            return self.read_iv_table_entry(owner, *field);
        }
        if compare_ibis_word(keyword, "Rising_Waveform") {
            return self.read_waveform(None, IbisWaveformType::Rising);
        }
        if compare_ibis_word(keyword, "Falling_Waveform") {
            return self.read_waveform(None, IbisWaveformType::Falling);
        }
        if compare_ibis_word(keyword, "Ramp") {
            return self.read_ramp();
        }
        if compare_ibis_word(keyword, "Model_Spec") {
            self.continue_ = IbisParserContinue::ModelSpec;
            return true;
        }
        if compare_ibis_word(keyword, "Receiver_Thresholds") {
            self.continue_ = IbisParserContinue::RxThresholds;
            return true;
        }
        if let Some(get) = value_of(keyword) {
            return self.read_model_value(model, get);
        }
        if compare_ibis_word(keyword, "Algorithmic_Model") {
            self.context = IbisParserContext::AlgorithmicModel;
            self.continue_ = IbisParserContinue::AlgorithmicModel;
            return true;
        }
        if compare_ibis_word(keyword, "Add_Submodel") {
            return self.read_add_submodel();
        }
        self.change_context(keyword)
    }

    pub(super) fn read_model_value(&mut self, model: usize, get: ModelValue) -> bool {
        let mut value = *get(&mut self.ibis_file.models[model]);
        let status = self.read_typ_min_max_value(&mut value);
        *get(&mut self.ibis_file.models[model]) = value;
        status
    }

    pub(super) fn read_submodel_spec(&mut self) -> bool {
        self.continue_ = IbisParserContinue::SubmodelSpec;
        self.skip_whitespaces();
        let Some(subparam) = self.read_word() else { return true };
        let name = self.current_submodel.clone().expect("a submodel");
        let mut submodel = self.ibis_file.submodels[&name].clone();
        let status = match subparam.as_str() {
            "Off_delay" => self.read_typ_min_max_value(&mut submodel.off_delay),
            "V_trigger_r" => self.read_typ_min_max_value(&mut submodel.v_trigger_r),
            "V_trigger_f" => self.read_typ_min_max_value(&mut submodel.v_trigger_f),
            _ => {
                self.report(&format!("{subparam} is not a recognised Submodel Spec subparameter."), Severity::Error);
                false
            }
        };
        self.ibis_file.submodels.insert(name, submodel);
        status
    }

    pub(super) fn parse_submodel(&mut self, keyword: &str) -> bool {
        let owner = Owner::Submodel(self.current_submodel.clone().expect("a submodel"));
        let table = [
            ("Pullup", IvTableField::Pullup),
            ("Pulldown", IvTableField::Pulldown),
            ("GND_Clamp", IvTableField::GndClamp),
            ("POWER_Clamp", IvTableField::PowerClamp),
            ("GND_Pulse", IvTableField::GndPulse),
            ("POWER_Pulse", IvTableField::PowerPulse),
        ];
        if compare_ibis_word(keyword, "Submodel_Spec") {
            self.read_submodel_spec()
        } else if let Some((_, field)) = table.iter().find(|(name, _)| compare_ibis_word(keyword, name)) {
            self.read_iv_table_entry(owner, *field)
        } else if compare_ibis_word(keyword, "Rising_Waveform") {
            self.read_waveform(None, IbisWaveformType::Rising)
        } else if compare_ibis_word(keyword, "Falling_Waveform") {
            self.read_waveform(None, IbisWaveformType::Falling)
        } else if compare_ibis_word(keyword, "Ramp") {
            self.read_ramp()
        } else {
            self.change_context(keyword)
        }
    }

    pub(super) fn read_model_selector(&mut self) -> bool {
        let Some(model_name) = self.read_word() else { return false };
        let mut entry = IbisModelSelectorEntry { model_name, model_description: String::new() };
        let status = self.read_string(&mut entry.model_description);
        self.ibis_file.model_selectors[self.current_model_selector.expect("a model selector")].models.push(entry);
        status
    }

    pub(super) fn read_numeric_subparam(&mut self, subparam: &str, dest: &mut f64) -> bool {
        if subparam.len() >= self.line_length {
            return false;
        }
        let old_index = self.line_index;
        self.line_index = subparam.len();
        if &self.buffer[self.line_offset..self.line_offset + subparam.len()] != subparam.as_bytes() {
            self.line_index = old_index;
            return false;
        }
        self.skip_whitespaces();
        let mut status = self.at(self.line_index) == b'=';
        self.line_index += 1;
        if status {
            self.skip_whitespaces();
            status &= self.read_double(dest);
        }
        if !status {
            self.line_index = old_index;
        }
        status
    }

    pub(super) fn read_typ_min_max_value(&mut self, dest: &mut TypMinMaxValue) -> bool {
        self.skip_whitespaces();
        if !self.read_double(&mut dest.value[IbisCorner::Typ as usize]) {
            self.report("Typ-Min-Max Values requires at least Typ.", Severity::Error);
            return false;
        }
        self.read_double(&mut dest.value[IbisCorner::Min as usize]);
        self.read_double(&mut dest.value[IbisCorner::Max as usize]);
        true
    }

    pub(super) fn read_typ_min_max_value_subparam(&mut self, subparam: &str, dest: &mut TypMinMaxValue) -> bool {
        self.line_index = 0;
        if subparam.len() >= self.line_length {
            return false;
        }
        self.line_index = subparam.len();
        let name_matches = &self.buffer[self.line_offset..self.line_offset + subparam.len()] == subparam.as_bytes();
        if self.at(self.line_index) == b' ' && name_matches {
            self.read_typ_min_max_value(dest);
            true
        } else {
            false
        }
    }

    pub(super) fn read_model(&mut self) -> bool {
        let Some(subparam) = self.read_word() else { return true };
        if self.continue_ != IbisParserContinue::Model {
            self.report("Continued reading a model that did not begin. ( internal error )", Severity::Error);
            return false;
        }
        let index = self.current_model.expect("a model");
        let mut model = std::mem::take(&mut self.ibis_file.models[index]);
        let status = self.read_model_line(&subparam, &mut model);
        self.ibis_file.models[index] = model;
        self.continue_ = IbisParserContinue::Model;
        status
    }

    pub(super) fn read_model_line(&mut self, subparam: &str, model: &mut IbisModel) -> bool {
        if subparam.starts_with("Model_type") {
            let Some(word) = self.read_word() else {
                self.report("Internal Error while reading model_type", Severity::Error);
                return false;
            };
            let types = [
                ("Input", IbisModelType::InputStd),
                ("Output", IbisModelType::Output),
                ("I/O", IbisModelType::Io),
                ("3-state", IbisModelType::ThreeState),
                ("Open_drain", IbisModelType::OpenDrain),
                ("I/O_Open_drain", IbisModelType::IoOpenDrain),
                ("Open_sink", IbisModelType::OpenSink),
                ("I/O_open_sink", IbisModelType::IoOpenSink),
                ("Open_source", IbisModelType::OpenSource),
                ("I/O_open_source", IbisModelType::IoOpenSource),
                ("Input_ECL", IbisModelType::InputEcl),
                ("Output_ECL", IbisModelType::OutputEcl),
                ("I/O_ECL", IbisModelType::IoEcl),
                ("3-state_ECL", IbisModelType::ThreeStateEcl),
                ("Terminator", IbisModelType::Terminator),
                ("Series", IbisModelType::Series),
                ("Series_switch", IbisModelType::SeriesSwitch),
            ];
            match types.iter().find(|(name, _)| compare_ibis_word(&word, name)) {
                Some((_, model_type)) => model.model_type = *model_type,
                None => {
                    self.report(&format!("Unknown Model_type {word}"), Severity::Error);
                    return false;
                }
            }
            return true;
        }
        if subparam == "Enable" {
            let Some(word) = self.read_word() else {
                self.report("Internal Error while reading Enable", Severity::Error);
                return false;
            };
            match word.as_str() {
                "Active-High" => model.enable = IbisModelEnable::ActiveHigh,
                "Active-Low" => model.enable = IbisModelEnable::ActiveLow,
                _ => {
                    self.report(&format!("Unknown Enable: {word}"), Severity::Error);
                    return false;
                }
            }
            return true;
        }
        if subparam == "Polarity" {
            let Some(word) = self.read_word() else {
                self.report("Internal Error while reading Enable", Severity::Error);
                return false;
            };
            match word.as_str() {
                "Inverting" => model.polarity = IbisModelPolarity::Inverting,
                "Non-Inverting" => model.polarity = IbisModelPolarity::NonInverting,
                _ => {
                    self.report(&format!("Unknown polarity {word}"), Severity::Error);
                    return false;
                }
            }
            return true;
        }
        let numeric: [(&str, &mut f64); 6] = [
            ("Vinl", &mut model.vinl),
            ("Vinh", &mut model.vinh),
            ("Vref", &mut model.vref),
            ("Rref", &mut model.rref),
            ("Cref", &mut model.cref),
            ("Vmeas", &mut model.vmeas),
        ];
        for (name, dest) in numeric {
            if self.read_numeric_subparam(name, dest) {
                return true;
            }
        }
        let values: [(&str, &mut TypMinMaxValue); 5] = [
            ("C_comp", &mut model.c_comp),
            ("C_comp_gnd_clamp", &mut model.c_comp_gnd_clamp),
            ("C_comp_power_clamp", &mut model.c_comp_power_clamp),
            ("C_comp_pullup", &mut model.c_comp_pullup),
            ("C_comp_pulldown", &mut model.c_comp_pulldown),
        ];
        for (name, dest) in values {
            if self.read_typ_min_max_value_subparam(name, dest) {
                return true;
            }
        }
        false
    }

    pub(super) fn read_submodel(&mut self) -> bool {
        let Some(subparam) = self.read_word() else { return true };
        if subparam != "Submodel_type" {
            self.report(&format!("{subparam} is not a recognised Submodel subparameter."), Severity::Error);
            return false;
        }
        let Some(word) = self.read_word() else {
            self.report("The Submodel_type value is missing.", Severity::Error);
            return false;
        };
        let submodel_type = match word.as_str() {
            "Dynamic_clamp" => IbisSubmodelType::DynamicClamp,
            "Bus_hold" => IbisSubmodelType::BusHold,
            "Fall_back" => IbisSubmodelType::FallBack,
            _ => {
                self.report(&format!("{word} is not a recognised submodel type."), Severity::Error);
                return false;
            }
        };
        let name = self.current_submodel.as_ref().expect("a submodel");
        self.ibis_file.submodels.get_mut(name).expect("the current submodel").submodel_type = submodel_type;
        true
    }

    pub(super) fn iv_table_mut(&mut self, owner: &Owner, field: IvTableField) -> &mut IvTable {
        match owner {
            Owner::Model(index) => {
                let model = &mut self.ibis_file.models[*index];
                match field {
                    IvTableField::GndClamp => &mut model.gnd_clamp,
                    IvTableField::PowerClamp => &mut model.power_clamp,
                    IvTableField::Pullup => &mut model.pullup,
                    IvTableField::Pulldown => &mut model.pulldown,
                    IvTableField::IssoPu => &mut model.isso_pu,
                    IvTableField::IssoPd => &mut model.isso_pd,
                    IvTableField::CompositeCurrent => &mut model.composite_current,
                    IvTableField::GndPulse | IvTableField::PowerPulse => unreachable!("a model has no pulse table"),
                }
            }
            Owner::Submodel(name) => {
                let submodel = self.ibis_file.submodels.get_mut(name).expect("the current submodel");
                match field {
                    IvTableField::GndClamp => &mut submodel.gnd_clamp,
                    IvTableField::PowerClamp => &mut submodel.power_clamp,
                    IvTableField::Pullup => &mut submodel.pullup,
                    IvTableField::Pulldown => &mut submodel.pulldown,
                    IvTableField::GndPulse => &mut submodel.gnd_pulse,
                    IvTableField::PowerPulse => &mut submodel.power_pulse,
                    IvTableField::IssoPu | IvTableField::IssoPd | IvTableField::CompositeCurrent => {
                        unreachable!("a submodel has no ISSO or composite current table")
                    }
                }
            }
        }
    }

    pub(super) fn read_iv_table_entry(&mut self, owner: Owner, field: IvTableField) -> bool {
        let mut status = true;
        self.skip_whitespaces();
        let mut entry = IvTableEntry::default();
        if self.line_index < self.line_length {
            status &= self.read_double(&mut entry.v);
            if status && self.read_typ_min_max_value(&mut entry.i) {
                self.iv_table_mut(&owner, field).entries.push(entry);
            }
        }
        self.continue_ = IbisParserContinue::IvTable;
        self.current_iv_table = Some((owner, field));
        status
    }

    pub(super) fn waveforms_mut(&mut self, owner: &Owner, waveform_type: IbisWaveformType) -> &mut Vec<IbisWaveform> {
        let (rising, falling) = match owner {
            Owner::Model(index) => {
                let model = &mut self.ibis_file.models[*index];
                (&mut model.rising_waveforms, &mut model.falling_waveforms)
            }
            Owner::Submodel(name) => {
                let submodel = self.ibis_file.submodels.get_mut(name).expect("the current submodel");
                (&mut submodel.rising_waveforms, &mut submodel.falling_waveforms)
            }
        };
        match waveform_type {
            IbisWaveformType::Rising => rising,
            IbisWaveformType::Falling => falling,
        }
    }

    pub(super) fn read_waveform(&mut self, dest: Option<(Owner, IbisWaveformType, usize)>, waveform_type: IbisWaveformType) -> bool {
        let wf = if self.continue_ != IbisParserContinue::Waveform {
            let owner = match self.context {
                IbisParserContext::Model => Owner::Model(self.current_model.expect("a model")),
                IbisParserContext::Submodel => Owner::Submodel(self.current_submodel.clone().expect("a submodel")),
                _ => return false,
            };
            let waveforms = self.waveforms_mut(&owner, waveform_type);
            waveforms.push(IbisWaveform { waveform_type, ..IbisWaveform::default() });
            (owner, waveform_type, waveforms.len() - 1)
        } else {
            match dest {
                Some(dest) => dest,
                None => {
                    self.report("Internal error detected, a waveform should exist", Severity::Error);
                    return false;
                }
            }
        };
        let mut status = true;
        if !self.is_line_empty_from_cursor() {
            let (owner, kind, index) = wf.clone();
            let mut waveform = std::mem::take(&mut self.waveforms_mut(&owner, kind)[index]);
            let subparams: [(&str, WaveformValue); 9] = [
                ("R_fixture", |w| &mut w.r_fixture),
                ("L_fixture", |w| &mut w.l_fixture),
                ("C_fixture", |w| &mut w.c_fixture),
                ("V_fixture", |w| &mut w.v_fixture),
                ("V_fixture_min", |w| &mut w.v_fixture_min),
                ("V_fixture_max", |w| &mut w.v_fixture_max),
                ("R_dut", |w| &mut w.r_fixture),
                ("L_dut", |w| &mut w.l_fixture),
                ("C_dut", |w| &mut w.c_fixture),
            ];
            let read = subparams.iter().any(|(name, get)| self.read_numeric_subparam(name, get(&mut waveform)));
            self.waveforms_mut(&owner, kind)[index] = waveform;
            if !read {
                let Some((current_owner, current_kind, current_index)) = self.current_waveform.clone() else {
                    self.current_waveform = Some(wf);
                    self.continue_ = IbisParserContinue::Waveform;
                    return false;
                };
                let mut table = std::mem::take(&mut self.waveforms_mut(&current_owner, current_kind)[current_index].table);
                if !self.read_vt_table_entry(&mut table) {
                    status = false;
                }
                self.waveforms_mut(&current_owner, current_kind)[current_index].table = table;
            }
        }
        self.current_waveform = Some(wf);
        self.continue_ = IbisParserContinue::Waveform;
        status
    }

    pub(super) fn read_vt_table_entry(&mut self, dest: &mut VtTable) -> bool {
        let mut status = true;
        self.skip_whitespaces();
        let mut entry = VtTableEntry::default();
        if self.line_index < self.line_length {
            status &= self.read_double(&mut entry.t);
            status &= self.read_typ_min_max_value(&mut entry.v);
        }
        self.continue_ = IbisParserContinue::IvTable;
        if status {
            dest.entries.push(entry);
        }
        status
    }
}
