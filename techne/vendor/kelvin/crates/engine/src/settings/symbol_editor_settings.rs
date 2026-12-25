// Port of KiCad 10.0.8 eeschema/symbol_editor/symbol_editor_settings.cpp.

use std::collections::BTreeMap;
use serde_json::Value;
use crate::settings_struct;
use super::params::{Param, lambda_json};
use super::app_settings::AppSettingsBase;
use super::app_settings::migrate_lib_tree_width;
use super::json_settings::{JsonSettings, SettingsLoc};

settings_struct! {
    pub struct SymbolEditorSettings {
        group base: AppSettingsBase = AppSettingsBase::new("symbol_editor"),
        param aui_show_properties: bool = Param::new("aui.show_properties", true),
        param aui_properties_panel_width: i32 = Param::new("aui.properties_panel_width", -1),
        param aui_properties_splitter_proportion: f32 = Param::new("aui.properties_splitter_proportion", 0.5f32),
        param defaults_line_width: i32 = Param::new("defaults.line_width", 0),
        param defaults_text_size: i32 = Param::new("defaults.text_size", 50),
        param defaults_pin_length: i32 = Param::new("defaults.pin_length", 100),
        param defaults_pin_name_size: i32 = Param::new("defaults.pin_name_size", 50),
        param defaults_pin_num_size: i32 = Param::new("defaults.pin_num_size", 50),
        param repeat_label_delta: i32 = Param::new("repeat.label_delta", 1),
        param repeat_pin_step: i32 = Param::new("repeat.pin_step", 100),
        param show_pin_electrical_type: bool = Param::new("show_pin_electrical_type", true),
        param show_pin_alt_icons: bool = Param::new("show_pin_alt_icons", true),
        param show_hidden_lib_fields: bool = Param::new("show_hidden_lib_fields", true),
        param show_hidden_lib_pins: bool = Param::new("show_hidden_lib_pins", true),
        param drag_pins_along_with_edges: bool = Param::new("drag_pins_along_with_edges", true),
        param lib_table_width: i32 = Param::new("lib_table_width", 250),
        param library_sort_mode: i32 = Param::new("library.sort_mode", 0),
        param use_eeschema_color_settings: bool = Param::new("use_eeschema_color_settings", true),
        param editing_arc_edit_mode: i32 = Param::new("editing.arc_edit_mode", 0),
        param lib_field_editor_field_widths: BTreeMap<String, i32> = Param::new("lib_field_editor.field_widths", BTreeMap::<String, i32>::new()).clear_unknown_keys(),
        param lib_field_editor_sash_pos: i32 = Param::new("lib_field_editor.sash_pos", 400),
        param lib_field_editor_sidebar_collapsed: bool = Param::new("lib_field_editor.sidebar_collapsed", false),
        param pin_table_crossprobe_on_selection: bool = Param::new("pin_table.crossprobe_on_selection", true),
        param selection_filter: Value = lambda_json("selection_filter", serde_json::json!({"lockedItems": false, "symbols": true, "text": true, "wires": true, "labels": true, "pins": true, "graphics": true, "images": true, "otherItems": true})),
    }
}

pub const SYMBOL_EDITOR_SCHEMA_VERSION: i32 = 1;

pub fn new_symbol_editor_settings() -> JsonSettings<SymbolEditorSettings> {
    let mut settings = JsonSettings::new("symbol_editor", SettingsLoc::User, SYMBOL_EDITOR_SCHEMA_VERSION);
    settings.register_migration(0, 1, migrate_lib_tree_width);
    settings
}
