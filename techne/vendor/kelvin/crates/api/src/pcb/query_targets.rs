// Port of KiCad 10.0.8 pcbnew/pcb_target.cpp.

use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::item::Drawing;
use serde_json::{json, Value};

pub(super) fn answer(board: &Board) -> Value {
    let targets: Vec<Value> = board
        .drawings
        .iter()
        .filter_map(|drawing| match drawing {
            Drawing::Target(target) => Some(json!({
                "id": target.uuid.to_string(),
                "shape": i32::from(target.is_x),
                "x": target.pos.x,
                "y": target.pos.y,
                "size": target.size,
                "width": target.width,
                "layer": target.layer.0,
                "locked": target.locked,
            })),
            _ => None,
        })
        .collect();
    json!({ "targets": targets })
}
