// Port of KiCad 10.0.8 common/settings/grid_settings.cpp and include/settings/grid_settings.h.

use std::cmp::Ordering;

use serde_json::Value;

use super::params::ParamValue;
use crate::project::json;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grid {
    pub name: String,
    pub x: String,
    pub y: String,
}

impl Grid {
    pub fn new(name: &str, x: &str, y: &str) -> Grid {
        Grid { name: name.to_string(), x: x.to_string(), y: y.to_string() }
    }
}

impl PartialOrd for Grid {
    fn partial_cmp(&self, other: &Grid) -> Option<Ordering> {
        Some(self.name.cmp(&other.name))
    }
}

impl ParamValue for Grid {
    fn from_json(value: &Value) -> Option<Grid> {
        Some(Grid {
            name: json::at(value, "name")?.as_str()?.to_string(),
            x: json::at(value, "x")?.as_str()?.to_string(),
            y: json::at(value, "y")?.as_str()?.to_string(),
        })
    }

    fn to_json(&self) -> Value {
        serde_json::json!({ "name": self.name, "x": self.x, "y": self.y })
    }
}
