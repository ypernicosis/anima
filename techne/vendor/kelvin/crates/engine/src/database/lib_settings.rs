// Port of KiCad 10.0.8 common/database/database_lib_settings.cpp.

use std::path::Path;

use serde_json::Value;

use crate::settings::json_settings::{JsonSettings, SettingsError, SettingsLoc};
use crate::settings::params::Param;
use crate::settings_struct;

pub const DBLIB_SCHEMA_VERSION: i32 = 1;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DatabaseSource {
    pub dsn: String,
    pub username: String,
    pub password: String,
    pub timeout: i32,
    pub connection_string: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DatabaseFieldMapping {
    pub column: String,
    pub name: String,
    pub visible_on_add: bool,
    pub visible_in_chooser: bool,
    pub show_name: bool,
    pub inherit_properties: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MappableSymbolProperties {
    pub description: String,
    pub footprint_filters: String,
    pub keywords: String,
    pub exclude_from_sim: String,
    pub exclude_from_bom: String,
    pub exclude_from_board: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DatabaseLibTable {
    pub name: String,
    pub table: String,
    pub key_col: String,
    pub symbols_col: String,
    pub footprints_col: String,
    pub properties: MappableSymbolProperties,
    pub fields: Vec<DatabaseFieldMapping>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DatabaseCacheSettings {
    pub max_size: i32,
    pub max_age: i32,
}

settings_struct! {
    pub struct DatabaseLibParams {
        param dsn: String = Param::new("source.dsn", String::new()),
        param username: String = Param::new("source.username", String::new()),
        param password: String = Param::new("source.password", String::new()),
        param connection_string: String = Param::new("source.connection_string", String::new()),
        param timeout: i32 = Param::new("source.timeout_seconds", 2),
        param libraries: Value = Param::new("libraries", Value::Null),
        param cache_max_size: i32 = Param::new("cache.max_size", 256),
        param cache_max_age: i32 = Param::new("cache.max_age", 60),
        param globally_unique_keys: bool = Param::new("globally_unique_keys", false),
    }
}

#[derive(Debug)]
pub struct DatabaseLibSettings {
    settings: JsonSettings<DatabaseLibParams>,
    pub source: DatabaseSource,
    pub tables: Vec<DatabaseLibTable>,
    pub cache: DatabaseCacheSettings,
    pub globally_unique_keys: bool,
}

fn fetch_string(json: &Value, key: &str) -> String {
    json.get(key).and_then(Value::as_str).map(String::from).unwrap_or_default()
}

fn fetch_bool(json: &Value, key: &str) -> bool {
    json.get(key).and_then(Value::as_bool).unwrap_or_default()
}

fn required_string(entry: &Value, key: &str) -> Option<String> {
    entry.get(key).and_then(Value::as_str).map(String::from)
}

fn parse_table(entry: &Value) -> Option<DatabaseLibTable> {
    let mut table = DatabaseLibTable {
        name: required_string(entry, "name")?,
        table: required_string(entry, "table")?,
        key_col: required_string(entry, "key")?,
        symbols_col: required_string(entry, "symbols")?,
        footprints_col: required_string(entry, "footprints")?,
        ..DatabaseLibTable::default()
    };
    table.name.retain(|c| c != '/');

    if let Some(properties) = entry.get("properties").filter(|value| value.is_object()) {
        table.properties = MappableSymbolProperties {
            description: fetch_string(properties, "description"),
            footprint_filters: fetch_string(properties, "footprint_filters"),
            keywords: fetch_string(properties, "keywords"),
            exclude_from_bom: fetch_string(properties, "exclude_from_bom"),
            exclude_from_board: fetch_string(properties, "exclude_from_board"),
            exclude_from_sim: fetch_string(properties, "exclude_from_sim"),
        };
    }

    if let Some(fields) = entry.get("fields").and_then(Value::as_array) {
        for field in fields.iter().filter(|field| field.is_object() && !field.as_object().is_some_and(|map| map.is_empty())) {
            table.fields.push(DatabaseFieldMapping {
                column: fetch_string(field, "column"),
                name: fetch_string(field, "name"),
                visible_on_add: fetch_bool(field, "visible_on_add"),
                visible_in_chooser: fetch_bool(field, "visible_in_chooser"),
                show_name: fetch_bool(field, "show_name"),
                inherit_properties: fetch_bool(field, "inherit_properties"),
            });
        }
    }
    Some(table)
}

fn migrate_0_to_1(document: &mut Value) -> bool {
    let Some(libraries) = document.get_mut("libraries").and_then(Value::as_array_mut) else {
        return true;
    };
    for library in libraries {
        let renames: Vec<(&str, String)> = library
            .get("fields")
            .and_then(Value::as_array)
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|field| {
                        let name = field.get("name")?.as_str()?;
                        let column = field.get("column")?.as_str()?.to_string();
                        match name {
                            "ki_description" => Some(("description", column)),
                            "ki_fp_filters" => Some(("footprint_filters", column)),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (property, column) in renames {
            if !library.get("properties").is_some_and(Value::is_object) {
                library["properties"] = Value::Object(serde_json::Map::new());
            }
            library["properties"][property] = Value::String(column);
        }
    }
    true
}

impl DatabaseLibSettings {
    pub fn new(filename: &Path) -> DatabaseLibSettings {
        let full = filename.to_string_lossy();
        let stem = full.strip_suffix(".kicad_dbl").unwrap_or(&full);
        let mut settings = JsonSettings::new(stem, SettingsLoc::None, DBLIB_SCHEMA_VERSION);
        settings.file_ext = "kicad_dbl";
        settings.write_file = false;
        settings.register_migration(0, 1, migrate_0_to_1);
        let mut library = DatabaseLibSettings {
            settings,
            source: DatabaseSource::default(),
            tables: Vec::new(),
            cache: DatabaseCacheSettings::default(),
            globally_unique_keys: false,
        };
        library.copy_values();
        library
    }

    pub fn filename(&self) -> String {
        self.settings.full_filename()
    }

    pub fn load_from_file(&mut self) -> Result<(), SettingsError> {
        let outcome = self.settings.load_from_file(None);
        self.copy_values();
        outcome
    }

    fn copy_values(&mut self) {
        let values = &self.settings.values;
        self.source = DatabaseSource {
            dsn: values.dsn.clone(),
            username: values.username.clone(),
            password: values.password.clone(),
            timeout: values.timeout,
            connection_string: values.connection_string.clone(),
        };
        self.cache = DatabaseCacheSettings { max_size: values.cache_max_size, max_age: values.cache_max_age };
        self.globally_unique_keys = values.globally_unique_keys;
        self.tables.clear();
        if let Some(entries) = values.libraries.as_array() {
            for entry in entries.iter().filter(|entry| entry.is_object() && !entry.as_object().is_some_and(|map| map.is_empty())) {
                let Some(table) = parse_table(entry) else { break };
                self.tables.push(table);
            }
        }
    }
}
