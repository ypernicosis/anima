// Port of KiCad 10.0.8 common/project/board_project_settings.cpp: PARAM_VIEWPORT3D (the "board.3dviewports" list of the project file).
// The struct VIEWPORT3D of include/project/board_project_settings.h is here too.

use serde_json::{Value, json};

use super::project_file::ProjectFile;

pub const PATH: &str = "board.3dviewports";

pub type Matrix = [[f32; 4]; 4];

pub const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

const KEYS: [[&str; 4]; 4] = [["xx", "xy", "xz", "xw"], ["yx", "yy", "yz", "yw"], ["zx", "zy", "zz", "zw"], ["wx", "wy", "wz", "ww"]];

#[derive(Clone, Debug, PartialEq)]
pub struct Viewport3d {
    pub name: String,
    pub matrix: Matrix,
}

impl Viewport3d {
    pub fn to_json(&self) -> Value {
        let mut object = serde_json::Map::new();
        object.insert("name".into(), json!(self.name));
        for (column, keys) in KEYS.iter().enumerate() {
            for (row, key) in keys.iter().enumerate() {
                object.insert((*key).into(), json!(f64::from(self.matrix[column][row])));
            }
        }
        Value::Object(object)
    }

    pub fn from_json(value: &Value) -> Option<Viewport3d> {
        let name = value.get("name")?.as_str()?.to_owned();
        let mut matrix = IDENTITY;
        for (column, keys) in KEYS.iter().enumerate() {
            for (row, key) in keys.iter().enumerate() {
                if let Some(number) = value.get(*key).and_then(Value::as_f64) {
                    matrix[column][row] = number as f32;
                }
            }
        }
        Some(Viewport3d { name, matrix })
    }
}

pub fn viewports_3d(file: &ProjectFile) -> Vec<Viewport3d> {
    let Some(Value::Array(items)) = file.get(PATH) else { return Vec::new() };
    let mut viewports: Vec<Viewport3d> = Vec::new();
    for viewport in items.iter().filter_map(Viewport3d::from_json) {
        if !viewports.iter().any(|existing| existing.name == viewport.name) {
            viewports.push(viewport);
        }
    }
    viewports.sort_by(|a, b| a.name.cmp(&b.name));
    viewports
}
