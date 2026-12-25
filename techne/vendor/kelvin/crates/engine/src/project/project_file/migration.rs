// Port of KiCad 10.0.8 common/project/project_file.cpp (migrateSchema1To2, migrateSchema2To3) and common/project/net_settings.cpp (migrateSchema0to1 to migrateSchema4to5).

use serde_json::{Value, json};

use super::ProjectFile;
use crate::pcb::overbar::convert_to_new_overbar_notation;
use crate::settings::layer_settings_utils::{migrate_to_named_render_layers, migrate_to_v9_layers};

pub const NET_SETTINGS_SCHEMA_VERSION: i64 = 5;
const DEFAULT_NET_CLASS: &str = "Default";

fn classes_mut(net_settings: &mut Value) -> Option<&mut Vec<Value>> {
    net_settings.get_mut("classes")?.as_array_mut()
}

fn net_names(class: &Value) -> Option<Vec<String>> {
    Some(class.get("nets")?.as_array()?.iter().filter_map(Value::as_str).map(String::from).collect())
}

fn migrate_net_schema_0_to_1(net_settings: &mut Value) {
    for class in classes_mut(net_settings).into_iter().flatten() {
        if let Some(nets) = net_names(class) {
            class["nets"] = Value::Array(nets.iter().map(|net| json!(convert_to_new_overbar_notation(net))).collect());
        }
    }
}

fn migrate_net_schema_2_to_3(net_settings: &mut Value) {
    let Some(classes) = classes_mut(net_settings) else { return };
    let mut patterns = Vec::new();
    for class in classes.iter() {
        let (Some(name), Some(nets)) = (class.get("name").and_then(Value::as_str), net_names(class)) else { continue };
        patterns.extend(nets.into_iter().map(|net| json!({ "pattern": net, "netclass": name })));
    }
    net_settings["netclass_patterns"] = Value::Array(patterns);
}

fn migrate_net_schema_3_to_4(net_settings: &mut Value) {
    if let Some(classes) = classes_mut(net_settings) {
        let mut priority = 0;
        for class in classes {
            if class.get("name").and_then(Value::as_str) == Some(DEFAULT_NET_CLASS) {
                class["priority"] = json!(i32::MAX);
            } else {
                class["priority"] = json!(priority);
                priority += 1;
            }
        }
    }
    let Some(assignments) = net_settings.get_mut("netclass_assignments").and_then(Value::as_object_mut) else { return };
    for classes in assignments.values_mut() {
        if let Some(name) = classes.as_str() {
            *classes = if name.is_empty() { json!([]) } else { json!([name]) };
        }
    }
}

fn migrate_net_schema_4_to_5(net_settings: &mut Value) {
    for class in classes_mut(net_settings).into_iter().flatten() {
        class["tuning_profile"] = json!("");
    }
}

fn migrate_layer_presets(document: &mut Value, migrate: fn(&mut Value)) {
    let Some(presets) = document.pointer_mut("/board/layer_presets").and_then(Value::as_array_mut) else { return };
    presets.iter_mut().for_each(migrate);
}

impl ProjectFile {
    pub fn migrate(&mut self) -> bool {
        let project = self.migrate_project_schema();
        let nets = self.migrate_net_settings_schema();
        project && nets
    }

    fn migrate_project_schema(&mut self) -> bool {
        let Some(mut version) = self.schema_version() else { return true };
        while version < super::PROJECT_FILE_SCHEMA_VERSION {
            match version {
                1 => migrate_layer_presets(&mut self.document, migrate_to_v9_layers),
                2 => migrate_layer_presets(&mut self.document, migrate_to_named_render_layers),
                _ => return false,
            }
            version += 1;
            self.document["meta"]["version"] = json!(version);
        }
        true
    }

    fn migrate_net_settings_schema(&mut self) -> bool {
        let Some(net_settings) = self.document.get_mut("net_settings") else { return true };
        let Some(mut version) = net_settings.pointer("/meta/version").and_then(Value::as_i64).filter(|version| *version >= 0) else { return true };
        while version < NET_SETTINGS_SCHEMA_VERSION {
            match version {
                0 => migrate_net_schema_0_to_1(net_settings),
                1 => {}
                2 => migrate_net_schema_2_to_3(net_settings),
                3 => migrate_net_schema_3_to_4(net_settings),
                4 => migrate_net_schema_4_to_5(net_settings),
                _ => return false,
            }
            version += 1;
            net_settings["meta"]["version"] = json!(version);
        }
        true
    }
}
