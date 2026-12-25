// Port of KiCad 10.0.8 include/project/tuning_profiles.h (the profile data) and common/project/tuning_profiles.cpp (the reader of "tuning_profiles_impedance_geometric").

use std::collections::BTreeMap;

use serde_json::Value;

use crate::pcb::layer::{PcbLayerId, UNDEFINED_LAYER};
use crate::project::project_file::ProjectFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelayProfileViaOverrideEntry {
    pub signal_layer_from: PcbLayerId,
    pub signal_layer_to: PcbLayerId,
    pub via_layer_from: PcbLayerId,
    pub via_layer_to: PcbLayerId,
    pub delay: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DelayProfileTrackPropagationEntry {
    pub signal_layer: PcbLayerId,
    pub top_reference_layer: PcbLayerId,
    pub bottom_reference_layer: PcbLayerId,
    pub width: i32,
    pub diff_pair_gap: i32,
    pub delay: i32,
    pub enable_time_domain_tuning: bool,
}

impl Default for DelayProfileTrackPropagationEntry {
    fn default() -> Self {
        DelayProfileTrackPropagationEntry {
            signal_layer: UNDEFINED_LAYER,
            top_reference_layer: UNDEFINED_LAYER,
            bottom_reference_layer: UNDEFINED_LAYER,
            width: 0,
            diff_pair_gap: 0,
            delay: 0,
            enable_time_domain_tuning: false,
        }
    }
}

impl DelayProfileTrackPropagationEntry {
    pub fn get_delay(&self, force: bool) -> i32 {
        if self.enable_time_domain_tuning || force { self.delay } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileType {
    Single,
    Differential,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TuningProfile {
    pub profile_name: String,
    pub type_: ProfileType,
    pub target_impedance: f64,
    pub enable_time_domain_tuning: bool,
    pub track_propagation_entries: Vec<DelayProfileTrackPropagationEntry>,
    pub via_propagation_delay: i32,
    pub via_overrides: Vec<DelayProfileViaOverrideEntry>,
    pub track_propagation_entries_map: BTreeMap<PcbLayerId, DelayProfileTrackPropagationEntry>,
}

fn name_to_layer(entry: &Value, key: &str) -> PcbLayerId {
    PcbLayerId::name_to_layer(entry[key].as_str().unwrap_or_default()).unwrap_or(UNDEFINED_LAYER)
}

fn int(entry: &Value, key: &str) -> i32 {
    entry[key].as_i64().unwrap_or_default() as i32
}

fn read_via_override_configuration_line(entry: &Value) -> DelayProfileViaOverrideEntry {
    DelayProfileViaOverrideEntry {
        signal_layer_from: name_to_layer(entry, "signal_layer_from"),
        signal_layer_to: name_to_layer(entry, "signal_layer_to"),
        via_layer_from: name_to_layer(entry, "via_layer_from"),
        via_layer_to: name_to_layer(entry, "via_layer_to"),
        delay: int(entry, "delay"),
    }
}

fn read_user_defined_profile_configuration_line(entry: &Value) -> TuningProfile {
    let enable_time_domain_tuning = entry["enable_time_domain_tuning"].as_bool().unwrap_or_default();
    let mut track_entries = Vec::new();
    let mut track_entries_map = BTreeMap::new();

    for layer_entry in entry["layer_entries"].as_array().into_iter().flatten() {
        if !layer_entry.is_object() {
            continue;
        }
        let track_entry = DelayProfileTrackPropagationEntry {
            signal_layer: name_to_layer(layer_entry, "signal_layer"),
            top_reference_layer: name_to_layer(layer_entry, "top_reference_layer"),
            bottom_reference_layer: name_to_layer(layer_entry, "bottom_reference_layer"),
            width: int(layer_entry, "width"),
            diff_pair_gap: int(layer_entry, "diff_pair_gap"),
            delay: int(layer_entry, "delay"),
            enable_time_domain_tuning,
        };
        track_entries.push(track_entry);
        track_entries_map.insert(track_entry.signal_layer, track_entry);
    }

    let via_overrides = entry["via_overrides"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|via_entry| via_entry.is_object() && via_entry.get("signal_layer_from").is_some())
        .map(read_via_override_configuration_line)
        .collect();

    TuningProfile {
        profile_name: entry["profile_name"].as_str().unwrap_or_default().to_string(),
        type_: if int(entry, "type") == 1 { ProfileType::Differential } else { ProfileType::Single },
        target_impedance: entry["target_impedance"].as_f64().unwrap_or_default(),
        enable_time_domain_tuning,
        track_propagation_entries: track_entries,
        via_propagation_delay: int(entry, "via_prop_delay"),
        via_overrides,
        track_propagation_entries_map: track_entries_map,
    }
}

pub fn read_tuning_profiles(project: &ProjectFile) -> Vec<TuningProfile> {
    let Some(Value::Array(entries)) = project.get("tuning_profiles.tuning_profiles_impedance_geometric") else {
        return Vec::new();
    };
    entries
        .iter()
        .filter(|entry| entry.is_object() && entry.get("profile_name").is_some())
        .map(read_user_defined_profile_configuration_line)
        .collect()
}
