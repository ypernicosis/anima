use std::collections::BTreeMap;

use serde_json::Value;

use super::fetch::{Freshness, Request};
use super::{Fetcher, PartError, PartNumber};
use crate::geom::vector2d::V2D;

const PRODUCT_URL: &str = "https://easyeda.com/api/products";
const COMPONENT_URL: &str = "https://easyeda.com/api/components";
const SYMBOL_DOC_TYPE: u64 = 2;
const MODEL_URL: &str = "https://modules.easyeda.com/qAxj6KHrDKw4blvCG8QJPs7Y";
pub const UNIT_MM: f64 = 0.254;
const STEP_END: &[u8] = b"END-ISO-10303-21;";
const STEP_TAIL: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub origin: V2D,
    pub shapes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourcePin {
    pub number: String,
    pub name: String,
    pub code: String,
}

impl Sheet {
    pub fn pins(&self) -> impl Iterator<Item = SourcePin> + '_ {
        self.shapes.iter().filter(|shape| shape.starts_with("P~")).filter_map(|shape| {
            let mut segments = shape.split("^^");
            let main: Vec<&str> = segments.next()?.split('~').collect();
            let name = segments.nth(2).and_then(|text| text.split('~').nth(4)).unwrap_or_default();
            Some(SourcePin { number: main.get(3)?.replace(' ', "_"), name: name.trim().to_string(), code: main.get(2)?.to_string() })
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelRef {
    pub uuid: String,
    pub title: String,
    pub origin: Option<V2D>,
    pub rotation: [f64; 3],
    pub z: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub params: BTreeMap<String, String>,
    pub units: Vec<Sheet>,
    pub package: String,
    pub package_params: BTreeMap<String, String>,
    pub footprint: Sheet,
    pub model: Option<ModelRef>,
}

pub fn component(fetcher: &Fetcher, number: &PartNumber) -> Result<Component, PartError> {
    let key = format!("component/{number}.json");
    let what = format!("the drawing of {number}");
    let request = || Ok(Request::Get(format!("{COMPONENT_URL}/{}?version=6.4.19.5", symbol_uuid(fetcher, number)?)));
    fetcher
        .fetch(&key, &what, Freshness::Forever, request, |bytes| parse_component(bytes, number))
        .map(|(component, _)| component)
        .map_err(|error| error.recover(&format!("kelvin lib import {number} --refresh")))
}

fn symbol_uuid(fetcher: &Fetcher, number: &PartNumber) -> Result<String, PartError> {
    let key = format!("uuids/{number}.json");
    let what = format!("the drawing list of {number}");
    let request = || Ok(Request::Get(format!("{PRODUCT_URL}/{number}/svgs")));
    fetcher.fetch(&key, &what, Freshness::Forever, request, |bytes| parse_symbol_uuid(bytes, number)).map(|(uuid, _)| uuid)
}

fn parse_symbol_uuid(bytes: &[u8], number: &PartNumber) -> Result<String, PartError> {
    let root: Value = serde_json::from_slice(bytes).map_err(|error| PartError::BadResponse { what: format!("the drawing list of {number}"), message: error.to_string() })?;
    let symbol = root["result"].as_array().into_iter().flatten().find(|drawing| drawing["docType"].as_u64() == Some(SYMBOL_DOC_TYPE));
    let uuid = symbol.and_then(|drawing| drawing["component_uuid"].as_str()).filter(|uuid| !uuid.is_empty() && uuid.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    match uuid {
        Some(uuid) if root["success"].as_bool() == Some(true) => Ok(uuid.to_string()),
        _ => Err(PartError::NotFound(number.to_string())),
    }
}

pub fn model_step(fetcher: &Fetcher, model: &ModelRef) -> Result<std::path::PathBuf, PartError> {
    if model.uuid.is_empty() || !model.uuid.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err(PartError::BadResponse { what: "the 3D model reference".to_string(), message: format!("{:?} is not a model id", model.uuid) });
    }
    let key = format!("model/{}.step", model.uuid);
    let url = format!("{MODEL_URL}/{}", model.uuid);
    let what = format!("the 3D model {}", model.title);
    fetcher.fetch(&key, &what, Freshness::Forever, || Ok(Request::Get(url)), |bytes| {
        let tail = &bytes[bytes.len().saturating_sub(STEP_TAIL)..];
        if !bytes.starts_with(b"ISO-10303-21") {
            Err(PartError::BadResponse { what: what.clone(), message: "the file is not a STEP file".to_string() })
        } else if !tail.windows(STEP_END.len()).any(|window| window == STEP_END) {
            Err(PartError::BadResponse { what: what.clone(), message: "the STEP file is cut off".to_string() })
        } else {
            Ok(())
        }
    })?;
    Ok(fetcher.path_of(&key))
}

pub fn parse_component(bytes: &[u8], number: &PartNumber) -> Result<Component, PartError> {
    let bad = |message: &str| PartError::BadResponse { what: format!("the reply for {number}"), message: message.to_string() };
    let root: Value = serde_json::from_slice(bytes).map_err(|error| bad(&error.to_string()))?;
    if root["success"].as_bool() != Some(true) {
        return match root["code"].as_i64() {
            Some(404) => Err(PartError::NotFound(number.to_string())),
            _ => Err(bad(root["message"].as_str().unwrap_or("the request was not successful"))),
        };
    }
    let result = &root["result"];
    if result.is_null() {
        return Err(PartError::NotFound(number.to_string()));
    }
    let missing = |what: &'static str| PartError::NoDrawing { number: number.to_string(), missing: what };
    let head = &result["dataStr"]["head"];
    let params = string_map(&head["c_para"]);
    let subparts: Vec<Sheet> =
        result["subparts"].as_array().into_iter().flatten().filter_map(|subpart| symbol_sheet_of(&subpart["dataStr"])).filter(has_pins).collect();
    let units = if subparts.is_empty() { symbol_sheet_of(&result["dataStr"]).filter(has_pins).into_iter().collect() } else { subparts };
    if units.is_empty() {
        return Err(missing("symbol with pins"));
    }
    let package = &result["packageDetail"];
    let footprint = sheet_of(&package["dataStr"]).filter(|sheet| sheet.shapes.iter().any(|shape| shape.starts_with("PAD~"))).ok_or_else(|| missing("footprint with pads"))?;
    let package_params = string_map(&package["dataStr"]["head"]["c_para"]);
    let title = result["title"].as_str().unwrap_or_default().trim().to_string();
    let package_title = package["title"].as_str().map(str::trim).filter(|title| !title.is_empty());
    let package_name = package_title.map(str::to_string).or_else(|| package_params.get("package").cloned()).unwrap_or_else(|| title.clone());
    Ok(Component {
        model: model_of(&footprint),
        title,
        description: result["description"].as_str().unwrap_or_default().trim().to_string(),
        tags: result["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
        params,
        units,
        package: package_name,
        package_params,
        footprint,
    })
}

fn has_pins(sheet: &Sheet) -> bool {
    sheet.shapes.iter().any(|shape| shape.starts_with("P~"))
}

fn number_of(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok())).filter(|number| number.is_finite())
}

fn sheet_of(data: &Value) -> Option<Sheet> {
    let origin = V2D::new(number_of(&data["head"]["x"])?, number_of(&data["head"]["y"])?);
    let shapes = data["shape"].as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect();
    Some(Sheet { origin, shapes })
}

fn symbol_sheet_of(data: &Value) -> Option<Sheet> {
    let sheet = sheet_of(data)?;
    Some(Sheet { shapes: sheet.shapes.iter().map(|shape| with_displayed_pin_number(shape)).collect(), ..sheet })
}

fn with_displayed_pin_number(shape: &str) -> String {
    let sections: Vec<&str> = shape.split("^^").collect();
    let displayed = sections.get(4).and_then(|number| number.split('~').nth(4)).map(str::trim).filter(|number| !number.is_empty());
    let mut main: Vec<&str> = sections[0].split('~').collect();
    match displayed {
        Some(displayed) if shape.starts_with("P~") && main.len() > 3 => {
            main[3] = displayed;
            let main = main.join("~");
            std::iter::once(main.as_str()).chain(sections[1..].iter().copied()).collect::<Vec<_>>().join("^^")
        }
        _ => shape.to_string(),
    }
}

fn string_map(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| {
            let text = match value {
                Value::String(text) => text.trim().to_string(),
                Value::Number(number) => number.to_string(),
                _ => return None,
            };
            (!text.is_empty()).then(|| (key.clone(), text))
        })
        .collect()
}

fn model_of(footprint: &Sheet) -> Option<ModelRef> {
    footprint.shapes.iter().filter_map(|shape| shape.strip_prefix("SVGNODE~")).find_map(|body| {
        let json = body.split('~').next()?;
        let node: Value = serde_json::from_str(json).ok()?;
        let attributes = &node["attrs"];
        if attributes["c_etype"].as_str() != Some("outline3D") {
            return None;
        }
        let text = |key: &str| attributes[key].as_str().unwrap_or_default().trim();
        let triple = |key: &str| {
            let mut parts = text(key).split(',').map(|part| part.trim().parse::<f64>().unwrap_or(0.0));
            [parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0)]
        };
        let mut origin = text("c_origin").split(',').filter_map(|part| part.trim().parse::<f64>().ok());
        let origin = origin.next().zip(origin.next()).map(|(x, y)| V2D::new(x, y));
        Some(ModelRef {
            uuid: text("uuid").to_string(),
            title: text("title").to_string(),
            origin,
            rotation: triple("c_rotation"),
            z: text("z").parse().unwrap_or(0.0),
        })
        .filter(|model| !model.uuid.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawing_list_names_the_symbol_to_fetch() {
        let number = PartNumber::parse("C5423").unwrap();
        let list = br#"{"success":true,"code":0,"result":[{"docType":2,"component_uuid":"bc21625e"},{"docType":6,"component_uuid":"d638e2f9"},{"docType":4,"component_uuid":"71450838"}]}"#;
        assert_eq!(parse_symbol_uuid(list, &number).unwrap(), "bc21625e");
        let undrawn = br#"{"success":false,"code":422,"message":"not drawn"}"#;
        assert!(matches!(parse_symbol_uuid(undrawn, &number), Err(PartError::NotFound(_))));
        let odd = br#"{"success":true,"result":[{"docType":2,"component_uuid":"../x"}]}"#;
        assert!(matches!(parse_symbol_uuid(odd, &number), Err(PartError::NotFound(_))));
    }
}
