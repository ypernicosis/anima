// Port of KiCad 10.0.8 common/jobs/job.h and common/jobs/job.cpp (JOB_PARAM, JOB_PARAM_LIST, JOB_PARAM_LSEQ, JOB).

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Number, Value};

#[derive(Debug, PartialEq)]
pub struct JobError {
    pub key: String,
    pub expected: &'static str,
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "job setting \"{}\" is not {}", self.key, self.expected)
    }
}

impl std::error::Error for JobError {}

pub trait Param: Sized {
    const EXPECTED: &'static str;
    fn from_json(value: &Value) -> Option<Self>;
    fn to_json(&self) -> Value;
    fn choices() -> Option<Vec<Value>> {
        None
    }
}

pub trait JobChoices {
    fn option_choices(&self, key: &str) -> Option<Vec<Value>>;
}

pub fn read<T: Param>(settings: &Value, key: &str, default: T) -> Result<T, JobError> {
    match settings.get(key) {
        None => Ok(default),
        Some(value) => T::from_json(value).ok_or(JobError { key: key.to_string(), expected: T::EXPECTED }),
    }
}

impl Param for String {
    const EXPECTED: &'static str = "a string";
    fn from_json(value: &Value) -> Option<Self> {
        value.as_str().map(str::to_string)
    }
    fn to_json(&self) -> Value {
        Value::String(self.clone())
    }
}

impl Param for bool {
    const EXPECTED: &'static str = "a boolean";
    fn from_json(value: &Value) -> Option<Self> {
        value.as_bool()
    }
    fn to_json(&self) -> Value {
        Value::Bool(*self)
    }
}

fn number_as_f64(value: &Value) -> Option<f64> {
    value.as_f64()
}

impl Param for i32 {
    const EXPECTED: &'static str = "a number";
    fn from_json(value: &Value) -> Option<Self> {
        number_as_f64(value).map(|n| n as i32)
    }
    fn to_json(&self) -> Value {
        Value::from(*self)
    }
}

impl Param for u32 {
    const EXPECTED: &'static str = "a number";
    fn from_json(value: &Value) -> Option<Self> {
        number_as_f64(value).map(|n| n as u32)
    }
    fn to_json(&self) -> Value {
        Value::from(*self)
    }
}

impl Param for f64 {
    const EXPECTED: &'static str = "a number";
    fn from_json(value: &Value) -> Option<Self> {
        number_as_f64(value)
    }
    fn to_json(&self) -> Value {
        Number::from_f64(*self).map_or(Value::Null, Value::Number)
    }
}

impl Param for Vec<String> {
    const EXPECTED: &'static str = "a list of strings";
    fn from_json(value: &Value) -> Option<Self> {
        match value {
            Value::Array(items) => items.iter().map(|item| item.as_str().map(str::to_string)).collect(),
            _ => Some(Vec::new()),
        }
    }
    fn to_json(&self) -> Value {
        Value::Array(self.iter().cloned().map(Value::String).collect())
    }
}

impl Param for [f64; 3] {
    const EXPECTED: &'static str = "an array of three numbers";
    fn from_json(value: &Value) -> Option<Self> {
        match value.as_array()?.as_slice() {
            [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
            _ => None,
        }
    }
    fn to_json(&self) -> Value {
        Value::Array(self.iter().map(|n| Number::from_f64(*n).map_or(Value::Null, Value::Number)).collect())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayerRef {
    Name(String),
    Id(i64),
}

impl Param for Vec<LayerRef> {
    const EXPECTED: &'static str = "a list of layers";
    fn from_json(value: &Value) -> Option<Self> {
        let Value::Array(items) = value else { return Some(Vec::new()) };
        items
            .iter()
            .map(|item| match item {
                Value::String(name) => Some(LayerRef::Name(name.clone())),
                other => other.as_f64().map(|id| LayerRef::Id(id as i64)),
            })
            .collect()
    }
    fn to_json(&self) -> Value {
        Value::Array(
            self.iter()
                .map(|layer| match layer {
                    LayerRef::Name(name) => Value::String(name.clone()),
                    LayerRef::Id(id) => Value::from(*id),
                })
                .collect(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MillimetresInFile(pub f64);

const IU_PER_MM: f64 = 1_000_000.0;

impl Param for MillimetresInFile {
    const EXPECTED: &'static str = "a number";
    fn from_json(value: &Value) -> Option<Self> {
        number_as_f64(value).map(|mm| MillimetresInFile(mm * IU_PER_MM))
    }
    fn to_json(&self) -> Value {
        (self.0 / IU_PER_MM).to_json()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobBase {
    pub description: String,
    pub output_path: String,
    pub working_output_path: String,
    pub var_overrides: BTreeMap<String, String>,
    pub path_variables: BTreeMap<String, String>,
    pub temp_output_directory: String,
    pub outputs: Vec<String>,
    pub output_path_is_directory: bool,
    pub board_cache: Option<crate::pcb::board_cache::BoardCache>,
}

impl JobBase {
    pub fn new(output_path_is_directory: bool) -> JobBase {
        JobBase {
            description: String::new(),
            output_path: String::new(),
            working_output_path: String::new(),
            var_overrides: BTreeMap::new(),
            path_variables: BTreeMap::new(),
            temp_output_directory: String::new(),
            outputs: Vec::new(),
            output_path_is_directory,
            board_cache: None,
        }
    }

    fn output_key(&self) -> &'static str {
        if self.output_path_is_directory { "output_dir" } else { "output_filename" }
    }

    pub fn set_configured_output_path(&mut self, path: &str) {
        self.output_path = path.to_string();
        self.working_output_path.clear();
    }

    pub fn read_params(&mut self, settings: &Value) -> Result<(), JobError> {
        self.description = read(settings, "description", self.description.clone())?;
        self.output_path = read(settings, self.output_key(), self.output_path.clone())?;
        Ok(())
    }

    pub fn write_params(&self, settings: &mut Map<String, Value>) {
        settings.insert("description".into(), self.description.to_json());
        settings.insert(self.output_key().into(), self.output_path.to_json());
    }
}

#[macro_export]
macro_rules! json_enum {
    ($(#[$meta:meta])* pub enum $name:ident { $first:ident = $first_name:tt $(, $variant:ident = $json_name:tt)* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $first, $($variant),* }

        impl $name {
            pub const ALL: &'static [$name] = &[$name::$first, $($name::$variant),*];

            pub fn json_value(self) -> ::serde_json::Value {
                match self {
                    $name::$first => $crate::json_name!($first_name),
                    $($name::$variant => $crate::json_name!($json_name),)*
                }
            }

            pub fn from_json_name(name: &str) -> Option<$name> {
                $name::ALL.iter().copied().find(|v| v.json_value().as_str() == Some(name))
            }
        }

        impl Default for $name {
            fn default() -> $name {
                $name::$first
            }
        }

        impl $crate::jobs::params::Param for $name {
            const EXPECTED: &'static str = "an enumeration name";
            fn from_json(value: &::serde_json::Value) -> Option<$name> {
                Some($name::ALL.iter().copied().find(|v| &v.json_value() == value).unwrap_or($name::$first))
            }
            fn to_json(&self) -> ::serde_json::Value {
                self.json_value()
            }
            fn choices() -> Option<Vec<::serde_json::Value>> {
                Some($name::ALL.iter().map(|v| v.json_value()).filter(|value| !value.is_null()).collect())
            }
        }
    };
}

#[macro_export]
macro_rules! json_name {
    (null) => {
        ::serde_json::Value::Null
    };
    ($name:literal) => {
        ::serde_json::Value::String($name.to_string())
    };
}

#[macro_export]
macro_rules! job_params {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( base : $dir:expr; )?
            $( parent $pfield:ident : $pty:ty; )*
            $( param $field:ident : $ty:ty = $key:literal => $default:expr; )*
            $( plain $nfield:ident : $nty:ty = $ndefault:expr; )*
            $( after_default |$this:ident| $after:block )?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name {
            $( #[doc = stringify!($dir)] pub base: $crate::jobs::params::JobBase, )?
            $( pub $pfield: $pty, )*
            $( pub $field: $ty, )*
            $( pub $nfield: $nty, )*
        }

        impl Default for $name {
            #[allow(unused_mut)]
            fn default() -> $name {
                let mut job = $name {
                    $( base: $crate::jobs::params::JobBase::new($dir), )?
                    $( $pfield: <$pty>::default(), )*
                    $( $field: $default, )*
                    $( $nfield: $ndefault, )*
                };
                $( { let $this = &mut job; $after } )?
                job
            }
        }

        impl $name {
            pub fn read_params(&mut self, settings: &::serde_json::Value) -> Result<(), $crate::jobs::params::JobError> {
                $( { let _ = stringify!($dir); self.base.read_params(settings)?; } )?
                $( self.$pfield.read_params(settings)?; )*
                $( self.$field = $crate::jobs::params::read(settings, $key, $default)?; )*
                Ok(())
            }

            pub fn choices(key: &str) -> Option<Vec<::serde_json::Value>> {
                $( if let Some(choices) = <$pty>::choices(key) { return Some(choices); } )*
                match key {
                    $( $key => <$ty as $crate::jobs::params::Param>::choices(), )*
                    _ => None,
                }
            }

            pub fn write_params(&self, settings: &mut ::serde_json::Map<String, ::serde_json::Value>) {
                $( { let _ = stringify!($dir); self.base.write_params(settings); } )?
                $( self.$pfield.write_params(settings); )*
                $( settings.insert($key.to_string(), $crate::jobs::params::Param::to_json(&self.$field)); )*
            }
        }

        impl $crate::jobs::params::JobChoices for $name {
            fn option_choices(&self, key: &str) -> Option<Vec<::serde_json::Value>> {
                $name::choices(key)
            }
        }
    };
}
