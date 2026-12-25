// Port of KiCad 10.0.8 pcbnew/pcbplot.cpp (PLOT_CONTROLLER::OpenPlotfile, PlotLayer, SetColorMode).

use std::path::Path;

use serde_json::json;

use crate::pcb::layer::PcbLayerId;

use super::jobs::LoadedBoard;
use super::params::PlotParams;
use super::script::run_script;

pub struct ControllerPlot<'a> {
    pub layers: &'a [PcbLayerId],
    pub single_layer: bool,
    pub sheet_name: &'a str,
    pub sheet_path: &'a str,
    pub color_mode: Option<bool>,
    pub kicad_version: bool,
}

pub fn plot_controller_layers(loaded: &LoadedBoard, variant: &str, opts: &PlotParams, request: &ControllerPlot, path: &Path) -> Result<(), String> {
    let layers: Vec<i32> = request.layers.iter().map(|layer| layer.0).collect();
    let ops = [json!({"op": "@plot_layer", "args": [layers, request.single_layer]}), json!({"op": "@close"})];
    run_script(loaded, variant, opts, request, &ops, path).map(|_| ())
}
