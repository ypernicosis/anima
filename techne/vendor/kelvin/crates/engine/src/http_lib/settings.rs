// Port of KiCad 10.0.8 common/http_lib/http_lib_settings.cpp and include/http_lib/http_lib_settings.h.

use std::path::Path;

use crate::settings::json_settings::{JsonSettings, SettingsError, SettingsLoc};
use crate::settings::params::Param;
use crate::settings_struct;

pub const HTTPLIB_SCHEMA_VERSION: i32 = 1;

pub const SUPPORTED_API_VERSION: &str = "v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HttpLibSourceType {
    RestApi,
    #[default]
    Invalid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpLibSource {
    pub source_type: HttpLibSourceType,
    pub root_url: String,
    pub api_version: String,
    pub token: String,
    pub timeout_parts: i32,
    pub timeout_categories: i32,
}

impl Default for HttpLibSource {
    fn default() -> HttpLibSource {
        HttpLibSource {
            source_type: HttpLibSourceType::Invalid,
            root_url: String::new(),
            api_version: String::new(),
            token: String::new(),
            timeout_parts: 30,
            timeout_categories: 600,
        }
    }
}

pub type FieldType = (String, bool);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HttpLibPart {
    pub id: String,
    pub name: String,
    pub symbol_id_str: String,
    pub exclude_from_bom: bool,
    pub exclude_from_board: bool,
    pub exclude_from_sim: bool,
    pub last_cached: i64,
    pub details_loaded: bool,
    pub desc: String,
    pub keywords: String,
    pub fp_filters: Vec<String>,
    pub fields: Vec<(String, FieldType)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct HttpLibCategory {
    pub id: String,
    pub name: String,
    pub description: String,
    pub last_cached: i64,
    pub cached_parts: Vec<HttpLibPart>,
}

settings_struct! {
    pub struct HttpLibParams {
        param source_type: String = Param::new("source.type", String::new()),
        param api_version: String = Param::new("source.api_version", String::new()),
        param root_url: String = Param::new("source.root_url", String::new()),
        param token: String = Param::new("source.token", String::new()),
        param timeout_parts: i32 = Param::new("source.timeout_parts_seconds", 30),
        param timeout_categories: i32 = Param::new("source.timeout_categories_seconds", 600),
    }
}

#[derive(Debug)]
pub struct HttpLibSettings {
    settings: JsonSettings<HttpLibParams>,
    pub source: HttpLibSource,
    source_type: String,
}

impl HttpLibSettings {
    pub fn new(filename: &Path) -> HttpLibSettings {
        let full = filename.to_string_lossy();
        let stem = full.strip_suffix(".kicad_httplib").unwrap_or(&full);
        let mut settings = JsonSettings::new(stem, SettingsLoc::None, HTTPLIB_SCHEMA_VERSION);
        settings.file_ext = "kicad_httplib";
        settings.write_file = false;
        HttpLibSettings { settings, source: HttpLibSource::default(), source_type: String::new() }
    }

    pub fn load_from_file(&mut self) -> Result<(), SettingsError> {
        let outcome = self.settings.load_from_file(None);
        let values = &self.settings.values;
        self.source_type = values.source_type.clone();
        self.source = HttpLibSource {
            source_type: HttpLibSourceType::Invalid,
            root_url: values.root_url.clone(),
            api_version: values.api_version.clone(),
            token: values.token.clone(),
            timeout_parts: values.timeout_parts,
            timeout_categories: values.timeout_categories,
        };
        outcome
    }

    pub fn source_type_of(&self) -> HttpLibSourceType {
        if self.source_type == "REST_API" { HttpLibSourceType::RestApi } else { HttpLibSourceType::Invalid }
    }

    pub fn supported_api_version(&self) -> &'static str {
        SUPPORTED_API_VERSION
    }
}
