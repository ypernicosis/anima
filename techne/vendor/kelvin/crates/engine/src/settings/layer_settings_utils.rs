// Port of KiCad 10.0.8 common/settings/layer_settings_utils.cpp, include/settings/layer_settings_utils.h and PARAM_LAYER_PRESET::MigrateToV9Layers/MigrateToNamedRenderLayers from common/project/board_project_settings.cpp.

use serde_json::Value;

use super::layer_id::board_layer_from_legacy_id;
use super::layer_ids::*;

pub const VISIBILITY_LAYERS: [(&str, i32); 22] = [
    ("tracks", LAYER_TRACKS),
    ("vias", LAYER_VIAS),
    ("pads", LAYER_PADS),
    ("zones", LAYER_ZONES),
    ("shapes", LAYER_FILLED_SHAPES),
    ("bitmaps", LAYER_DRAW_BITMAPS),
    ("footprints_front", LAYER_FOOTPRINTS_FR),
    ("footprints_back", LAYER_FOOTPRINTS_BK),
    ("footprint_values", LAYER_FP_VALUES),
    ("footprint_references", LAYER_FP_REFERENCES),
    ("footprint_text", LAYER_FP_TEXT),
    ("footprint_anchors", LAYER_ANCHOR),
    ("ly_points", LAYER_POINTS),
    ("ratsnest", LAYER_RATSNEST),
    ("drc_warnings", LAYER_DRC_WARNING),
    ("drc_errors", LAYER_DRC_ERROR),
    ("drc_exclusions", LAYER_DRC_EXCLUSION),
    ("locked_item_shadows", LAYER_LOCKED_ITEM_SHADOW),
    ("conflict_shadows", LAYER_CONFLICTS_SHADOW),
    ("board_outline_area", LAYER_BOARD_OUTLINE_AREA),
    ("drawing_sheet", LAYER_DRAWINGSHEET),
    ("grid", LAYER_GRID),
];

pub fn render_layer_from_visibility_string(name: &str) -> Option<i32> {
    VISIBILITY_LAYERS.iter().find(|(visibility, _)| visibility.eq_ignore_ascii_case(name)).map(|(_, layer)| *layer)
}

pub fn visibility_layer_from_render_layer(layer: i32) -> Option<&'static str> {
    VISIBILITY_LAYERS.iter().find(|(_, render)| *render == layer).map(|(name, _)| *name)
}

pub fn migrate_to_v9_layers(json: &mut Value) {
    let Some(members) = json.as_object_mut() else {
        return;
    };
    let Some(layers) = members.get("layers") else {
        return;
    };
    let new_layers: Vec<Value> = layers.as_array().into_iter().flatten().filter_map(Value::as_i64).map(|layer| Value::from(board_layer_from_legacy_id(layer as i32))).collect();
    members.insert("layers".to_string(), Value::Array(new_layers));
    if let Some(active) = members.get("activeLayer").and_then(Value::as_i64) {
        members.insert("activeLayer".to_string(), Value::from(board_layer_from_legacy_id(active as i32)));
    }
}

pub fn migrate_to_named_render_layers(json: &mut Value) {
    const V8_GAL_LAYER_ID_START: i32 = 125;
    let Some(members) = json.as_object_mut() else {
        return;
    };
    let Some(render_layers) = members.get("renderLayers") else {
        return;
    };
    let names: Vec<Value> = render_layers
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter_map(|layer| visibility_layer_from_render_layer(GAL_LAYER_ID_START + (layer as i32 - V8_GAL_LAYER_ID_START)))
        .map(|name| Value::String(name.to_string()))
        .collect();
    members.insert("renderLayers".to_string(), Value::Array(names));
}
