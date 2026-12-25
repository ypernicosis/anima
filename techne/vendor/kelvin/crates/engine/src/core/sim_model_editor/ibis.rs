// Port of KiCad 10.0.8 eeschema/dialogs/dialog_sim_model.cpp (updateIbisWidgets, onModelNameChoice, onPinCombobox, onPinModelCombobox, onDifferentialCheckbox, onWaveformChoice and the IBIS fields of TransferDataFromWindow) and eeschema/sim/sim_model_ibis.cpp (ChangePin).

use serde_json::{Value, json};

use crate::sim::Reporter;
use crate::sim::kibis::{Kibis, KibisPin};
use crate::sim::lib_mgr::SimLibMgr;
use crate::sim::library::{LIBRARY_FIELD, NAME_FIELD};
use crate::sim::model::{IBIS_DIFF_FIELD, IBIS_MODEL_FIELD, IBIS_PIN_FIELD, SimModel};
use crate::sim::types::{ALL_TYPES, Type, type_info};
use crate::sim::value::Notation;

use super::super::CommandError;
use super::{Session, Setup, field_text, set_text, store};

pub(super) const FIELDS: [&str; 3] = [IBIS_PIN_FIELD, IBIS_MODEL_FIELD, IBIS_DIFF_FIELD];

const WAVEFORMS: [Type; 4] = [Type::KibisDevice, Type::KibisDriverDc, Type::KibisDriverRect, Type::KibisDriverPrbs];

pub(super) fn is_waveform(model_type: Type) -> bool {
    WAVEFORMS.contains(&model_type)
}

struct Component {
    kibis: Kibis,
    index: usize,
}

impl Component {
    fn pins(&self) -> &[KibisPin] {
        &self.kibis.components[self.index].pins
    }

    fn pin(&self, number: &str) -> Option<&KibisPin> {
        self.pins().iter().find(|pin| pin.pin_number == number)
    }

    fn models_of(&self, pin: &KibisPin) -> Vec<String> {
        pin.models.iter().map(|&model| self.kibis.models[model].name.clone()).collect()
    }
}

fn component(mgr: &SimLibMgr, session: &Session) -> Option<Component> {
    let path = field_text(&session.fields, LIBRARY_FIELD);
    if path.is_empty() {
        return None;
    }
    let resolved = mgr.resolve_library_path(path, &mut Reporter::default());
    if !resolved.ends_with("ibs") {
        return None;
    }
    let kibis = Kibis::new(&resolved, &mut Reporter::default());
    if !kibis.valid {
        return None;
    }
    let index = kibis.get_component(field_text(&session.fields, NAME_FIELD))?;
    Some(Component { kibis, index })
}

pub(super) fn view(mgr: &SimLibMgr, session: &Session, model: &SimModel) -> Value {
    let Some(component) = component(mgr, session) else { return Value::Null };
    let selected_pin = field_text(&session.fields, IBIS_PIN_FIELD);
    let pin = component.pin(selected_pin);
    let can_diff = pin.is_some_and(KibisPin::is_diff_pin);
    let device = type_info(model.get_type()).device_type;
    let pins: Vec<Value> = component
        .pins()
        .iter()
        .map(|pin| json!({ "number": pin.pin_number, "label": format!("{} - {}", pin.pin_number, pin.signal_name), "selected": pin.pin_number == selected_pin }))
        .collect();
    let waveforms: Vec<Value> = WAVEFORMS
        .iter()
        .filter(|candidate| type_info(**candidate).device_type == device)
        .filter_map(|candidate| ALL_TYPES.iter().position(|known| known == candidate).map(|index| json!({ "index": index, "description": type_info(*candidate).description, "selected": *candidate == model.get_type() })))
        .collect();
    json!({
        "component": field_text(&session.fields, NAME_FIELD),
        "pins": pins,
        "models": pin.map(|pin| component.models_of(pin)).unwrap_or_default(),
        "model": field_text(&session.fields, IBIS_MODEL_FIELD),
        "can_diff": can_diff,
        "diff": can_diff && field_text(&session.fields, IBIS_DIFF_FIELD) == "1",
        "waveforms": waveforms,
    })
}

fn bad(message: String) -> CommandError {
    CommandError::argument("edit", message)
}

pub(super) fn apply_edit(setup: &Setup, mgr: &mut SimLibMgr, session: &mut Session, edit: &Value) -> Result<(), CommandError> {
    let text = |key: &str| edit[key].as_str().unwrap_or_default().to_string();
    let component = component(mgr, session).ok_or_else(|| bad("the library is no IBIS file that holds the chosen component".to_string()))?;
    match edit["op"].as_str().unwrap_or_default() {
        "set_ibis_pin" => {
            let number = text("pin");
            let pin = component.pin(&number).ok_or_else(|| bad(format!("the component has no pin '{number}'")))?;
            let models = component.models_of(pin);
            set_text(&mut session.fields, IBIS_PIN_FIELD, &number);
            set_text(&mut session.fields, IBIS_MODEL_FIELD, if models.len() == 1 { &models[0] } else { "" });
            if !pin.is_diff_pin() {
                set_text(&mut session.fields, IBIS_DIFF_FIELD, "");
            }
        }
        "set_ibis_model" => {
            let name = text("name");
            let pin = component.pin(field_text(&session.fields, IBIS_PIN_FIELD)).ok_or_else(|| bad("choose the pin first".to_string()))?;
            if !component.models_of(pin).contains(&name) {
                return Err(bad(format!("the pin has no model '{name}'")));
            }
            set_text(&mut session.fields, IBIS_MODEL_FIELD, &name);
        }
        "set_ibis_diff" => {
            let can_diff = component.pin(field_text(&session.fields, IBIS_PIN_FIELD)).is_some_and(KibisPin::is_diff_pin);
            let on = edit["on"].as_bool().unwrap_or(false) && can_diff;
            set_text(&mut session.fields, IBIS_DIFF_FIELD, if on { "1" } else { "" });
        }
        "choose_waveform" => {
            let index = edit["type"].as_u64().ok_or_else(|| bad("choose_waveform takes the index of a type".to_string()))?;
            let wanted = ALL_TYPES.get(index as usize).copied().filter(|candidate| is_waveform(*candidate)).ok_or_else(|| bad(format!("type {index} is no IBIS waveform")))?;
            let (_, old) = setup.model(mgr, session, &mut Reporter::default());
            let mut model = SimModel::create_with_pins(wanted, &setup.pin_numbers());
            for index in 0..model.get_param_count() {
                let name = model.get_param(index).info.name.clone();
                if let Some(param) = old.find_param(&name) {
                    let _ = model.set_param_value_by_name(&name, &param.value, Notation::Si);
                }
            }
            model.switch_single_ended_diff(field_text(&session.fields, IBIS_DIFF_FIELD) == "1");
            session.pins = None;
            store(session, &model);
            return Ok(());
        }
        other => return Err(bad(format!("unknown op '{other}'"))),
    }
    session.pins = None;
    let (_, model) = setup.model(mgr, session, &mut Reporter::default());
    store(session, &model);
    Ok(())
}
