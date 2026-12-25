// Port of KiCad 10.0.8 gerbview/dialogs/dialog_map_gerber_layers_to_pcb.cpp (findKnownGerbersLoaded and the automatic assignment of initDialog).

use std::path::Path;

use super::export_to_pcbnew::UNSELECTED_LAYER;
use super::image::GerberImage;
use crate::pcb::layer::{
    B_ADHES, B_CRTYD, B_CU, B_FAB, B_MASK, B_PASTE, B_SILKS, CMTS_USER, DWGS_USER, ECO1_USER, ECO2_USER, EDGE_CUTS, F_ADHES, F_CRTYD, F_CU,
    F_FAB, F_MASK, F_PASTE, F_SILKS, IN1_CU, MARGIN, PcbLayerId,
};

fn inner(number: i32) -> i32 {
    IN1_CU.0 + 2 * (number - 1)
}

fn number_in(text: &str, low: i32, high: i32) -> Option<i32> {
    let plain = !text.is_empty() && !text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit());
    plain.then(|| text.parse::<i32>().ok()).flatten().filter(|n| (low..=high).contains(n))
}

fn altium_layer(extension: &str) -> Option<i32> {
    let fixed = match extension {
        "GTL" => F_CU,
        "GBL" => B_CU,
        "GTP" => F_PASTE,
        "GBP" => B_PASTE,
        "GTO" => F_SILKS,
        "GBO" => B_SILKS,
        "GTS" => F_MASK,
        "GBS" => B_MASK,
        "GM1" => ECO1_USER,
        "GM2" => ECO2_USER,
        "GKO" => EDGE_CUTS,
        _ => return number_in(extension.strip_prefix('G')?, 1, 30).map(inner),
    };
    Some(fixed.0)
}

fn kicad_layer(suffix: &str) -> Option<i32> {
    let fixed = match suffix {
        "-F_Cu" => F_CU,
        "-B_Cu" => B_CU,
        "-B_Adhes" | "-B_Adhesive" => B_ADHES,
        "-F_Adhes" | "-F_Adhesive" => F_ADHES,
        "-B_Paste" => B_PASTE,
        "-F_Paste" => F_PASTE,
        "-B_SilkS" | "-B_Silkscreen" => B_SILKS,
        "-F_SilkS" | "-F_Silkscreen" => F_SILKS,
        "-B_Mask" => B_MASK,
        "-F_Mask" => F_MASK,
        "-F_Fab" => F_FAB,
        "-B_Fab" => B_FAB,
        "-Dwgs_User" => DWGS_USER,
        "-Cmts_User" => CMTS_USER,
        "-Eco1_User" => ECO1_USER,
        "-Eco2_User" => ECO2_USER,
        "-Edge_Cuts" => EDGE_CUTS,
        "-Margin" => MARGIN,
        "-F_Courtyard" => F_CRTYD,
        "-B_Courtyard" => B_CRTYD,
        _ => return number_in(suffix.strip_prefix("-In")?.strip_suffix("_Cu")?, 1, 30).map(inner),
    };
    Some(fixed.0)
}

fn x2_layer(name: &str) -> Option<i32> {
    let fixed = match name {
        "Top" => F_CU,
        "Bot" => B_CU,
        "BotGlue" => B_ADHES,
        "TopGlue" => F_ADHES,
        "BotPaste" => B_PASTE,
        "TopPaste" => F_PASTE,
        "BotLegend" => B_SILKS,
        "TopLegend" => F_SILKS,
        "BotSoldermask" => B_MASK,
        "TopSoldermask" => F_MASK,
        "FabricationDrawing" => DWGS_USER,
        "OtherDrawing" => CMTS_USER,
        "TopAssemblyDrawing" => F_FAB,
        "BotAssemblyDrawing" => B_FAB,
        "PProfile" | "NPProfile" => EDGE_CUTS,
        _ => return number_in(name.strip_prefix('L')?, 2, 30).map(|n| inner(n - 1)),
    };
    Some(fixed.0)
}

fn find_num_x2_gerbers_loaded(images: &[(&str, &GerberImage)], mapping: &mut [i32]) -> usize {
    let mut matches = 0;
    for (ii, (_, image)) in images.iter().enumerate() {
        if !image.is_x2 {
            continue;
        }
        let Some(x2) = &image.file_function else { return matches };
        let map_this = if x2.is_copper() {
            let side = x2.brd_layer_side();
            if side.eq_ignore_ascii_case("Inr") { x2.layer_id().to_owned() } else { side.to_owned() }
        } else {
            format!("{}{}", x2.layer_id(), x2.file_type())
        };
        if let Some(layer) = x2_layer(&map_this)
            && mapping[ii] == UNSELECTED_LAYER
        {
            mapping[ii] = layer;
            matches += 1;
        }
    }
    matches
}

fn find_num_kicad_gerbers_loaded(images: &[(&str, &GerberImage)], mapping: &mut [i32]) -> usize {
    let mut matches = 0;
    for (ii, (file_name, _)) in images.iter().enumerate() {
        let name = Path::new(file_name).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let suffix = name.rfind('-').map_or("", |dash| &name[dash..]);
        if let Some(layer) = kicad_layer(suffix)
            && mapping[ii] == UNSELECTED_LAYER
        {
            mapping[ii] = layer;
            matches += 1;
        }
    }
    matches
}

fn find_num_altium_gerbers_loaded(images: &[(&str, &GerberImage)], mapping: &mut [i32]) -> usize {
    let mut matches = 0;
    for (ii, (file_name, _)) in images.iter().enumerate() {
        let extension = Path::new(file_name).extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
        if let Some(layer) = altium_layer(&extension)
            && mapping[ii] == UNSELECTED_LAYER
        {
            mapping[ii] = layer;
            matches += 1;
        }
    }
    matches
}

pub fn find_known_gerbers_loaded(images: &[(&str, &GerberImage)]) -> (Vec<i32>, usize) {
    let mut mapping = vec![UNSELECTED_LAYER; images.len()];
    let count = find_num_x2_gerbers_loaded(images, &mut mapping) + find_num_kicad_gerbers_loaded(images, &mut mapping) + find_num_altium_gerbers_loaded(images, &mut mapping);
    (mapping, count)
}

pub fn export_copper_layer_count(mapping: &[i32]) -> i32 {
    let copper = (mapping.iter().filter(|&&layer| PcbLayerId(layer).is_copper()).count() as i32).max(2);
    copper + (copper & 1)
}
