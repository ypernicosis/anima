// Port of KiCad 10.0.8 pcbnew/python/scripting/pcbnew_utils_3d.cpp: the STEP model queries that the Python package pcbnew sends as KelvinQuery.

use std::path::Path;

use kelvin_engine::pcb::model3d::step::{load_model, Placement, SaveError, SHAPE_TOLERANCE};
use serde_json::{json, Value};

use crate::kiapi::common::ApiResponseStatus;
use crate::server::bad_request;

fn text<'a>(arguments: &'a Value, name: &str) -> Result<&'a str, ApiResponseStatus> {
    arguments.get(name).and_then(Value::as_str).ok_or_else(|| bad_request(format!("{name} is missing")))
}

fn placement(arguments: &Value) -> Result<Placement, ApiResponseStatus> {
    let scale = arguments.get("scale").and_then(Value::as_f64).ok_or_else(|| bad_request("scale is missing"))?;
    let offset = arguments.get("offset").and_then(Value::as_array).filter(|parts| parts.len() == 3).ok_or_else(|| bad_request("offset is missing"))?;
    let part = |index: usize| offset[index].as_f64().ok_or_else(|| bad_request("offset is not a list of numbers"));
    Ok(Placement { scale, offset: [part(0)?, part(1)?, part(2)?] })
}

pub(super) fn answer(arguments: &Value) -> Result<Value, ApiResponseStatus> {
    let path = Path::new(text(arguments, "path")?);
    match text(arguments, "method")? {
        "box" => Ok(match load_model(path) {
            Ok(model) => {
                let found = model.bounding_box();
                json!({ "loaded": true, "min": found.min, "max": found.max, "tolerance": SHAPE_TOLERANCE })
            }
            Err(_) => json!({ "loaded": false }),
        }),
        "save" => {
            let output = Path::new(text(arguments, "output")?);
            let saved = match load_model(path) {
                Ok(model) => match model.save(placement(arguments)?, output) {
                    Ok(()) => true,
                    Err(SaveError::NoSolid | SaveError::NonFinite | SaveError::Unwritable) => false,
                },
                Err(_) => false,
            };
            Ok(json!({ "saved": saved }))
        }
        other => Err(bad_request(format!("no step method {other}"))),
    }
}
