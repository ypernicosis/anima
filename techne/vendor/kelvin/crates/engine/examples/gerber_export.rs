use std::path::PathBuf;

use kelvin_engine::gerber::{self, ExportLayer, FileKind, UNDEFINED_LAYER, UNSELECTED_LAYER};
use kelvin_engine::pcb::layer::PcbLayerId;

fn main() {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let (out, files) = args.split_first().expect("usage: gerber_export OUT.kicad_pcb FILE...");
    let images: Vec<(String, FileKind, gerber::GerberImage)> = files
        .iter()
        .map(|path| {
            let (kind, image) = gerber::read_file(path).expect("readable plot file");
            (path.display().to_string(), kind, image)
        })
        .collect();
    let named: Vec<(&str, &gerber::GerberImage)> = images.iter().map(|(name, _, image)| (name.as_str(), image)).collect();
    let (mapping, known) = gerber::find_known_gerbers_loaded(&named);
    let copper = gerber::export_copper_layer_count(&mapping);
    let layers: Vec<ExportLayer> = images
        .iter()
        .zip(&mapping)
        .map(|((_, kind, image), &pcb_layer)| ExportLayer { image, excellon: *kind == FileKind::Excellon, pcb_layer })
        .collect();
    std::fs::write(out, gerber::export_pcb(&layers, copper)).expect("writable output");
    for ((name, _, _), &layer) in images.iter().zip(&mapping) {
        let target = match layer {
            UNSELECTED_LAYER => "-".to_owned(),
            UNDEFINED_LAYER => "holes".to_owned(),
            _ => PcbLayerId(layer).name(),
        };
        println!("{name}	{target}");
    }
    println!("{known} known layers, {copper} copper layers");
}
