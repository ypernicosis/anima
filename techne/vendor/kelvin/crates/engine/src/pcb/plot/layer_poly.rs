// Port of KiCad 10.0.8 pcbnew/plot_board_layers.cpp (GenerateLayerPoly, PlotSolderMaskLayer, PlotClippedSilkLayer) with
// pcbnew/pcb_table.cpp (TransformShapeToPolySet).

use crate::geom::corner_strategy::CornerStrategy;
use crate::geom::geometry_utils::DisableArcRadiusCorrection;
use crate::geom::shape::ErrorLoc;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::pcb::dimension_geom::dimension_to_polygon;
use crate::pcb::footprint::Footprint;
use crate::pcb::item::Drawing;
use crate::pcb::shape_hatch::transform_shape_to_poly_set;
use crate::pcb::zone_fill::items::target_to_polygon;
use crate::pcb::layer::*;
use crate::pcb::text::{FieldId, Text};
use crate::pcb::text_polygons::draw_rotation;
use crate::pcb::text_vars::shown_text;
use crate::pcb::track::BoardTrack;
use crate::plot::render_settings::RenderSettings;

use super::brditems::BoardPlotter;
use super::brditems_text::text_to_poly_set;
use super::layer_outlines::{table_graphic_items_to_poly_set, track_to_polygon, transform_pads_to_poly_set};
use super::layers::{plot_layer, plot_poly_set, PlotBoard};
use super::params::PlotParams;

fn item_to_poly_set(ctx: &PlotBoard, item: &Drawing, footprint: Option<&Footprint>, buffer: &mut ShapePolySet, layer: PcbLayerId, clearance: i32, settings: Option<&RenderSettings>) {
    let board = ctx.board;
    let max_error = board.design.max_error;
    match item {
        Drawing::Shape(shape) => {
            transform_shape_to_poly_set(board, shape, footprint, buffer, clearance, max_error, ErrorLoc::Outside);
        }
        Drawing::TextBox(textbox) => textbox.shape.transform_shape_to_polygon(buffer, clearance, max_error, ErrorLoc::Outside, false),
        Drawing::Table(table) if clearance <= 0 => table_graphic_items_to_poly_set(ctx, table, footprint, buffer, max_error, ErrorLoc::Outside, settings),
        Drawing::Table(table) => {
            let mut tmp = ShapePolySet::new();
            table_graphic_items_to_poly_set(ctx, table, footprint, &mut tmp, max_error, ErrorLoc::Outside, settings);
            tmp.inflate(clearance, CornerStrategy::ChamferAllCorners, max_error, false);
            buffer.append_set(&tmp);
        }
        Drawing::Barcode(barcode) => barcode.transform_shape_to_polygon(board, footprint, buffer, layer, clearance, max_error, ErrorLoc::Outside),
        Drawing::Dimension(dim) => dimension_to_polygon(board, footprint, dim, buffer, clearance, max_error, ErrorLoc::Outside),
        Drawing::Target(target) => target_to_polygon(target, buffer, clearance, max_error, ErrorLoc::Outside, false),
        Drawing::ReferenceImage(_) => {}
        Drawing::Text(_) => unreachable!("a text goes through TransformTextToPolySet"),
    }
}

fn generate_layer_poly(out: &mut BoardPlotter, ctx: &PlotBoard, layer: PcbLayerId, plot_fp_text: bool, plot_references: bool, plot_values: bool) -> ShapePolySet {
    let board = ctx.board;
    let max_error = board.design.max_error;
    let settings = out.p().render_settings().clone();
    let mut result = ShapePolySet::new();
    let mut inflate = 0;
    if layer == F_MASK || layer == B_MASK {
        inflate = board.design.solder_mask_min_width / 2 - 1;
    }
    let mut exact_polys = ShapePolySet::new();
    let handle_fp_text_item = |text: &Text, footprint: usize, result: &mut ShapePolySet, exact_polys: &mut ShapePolySet| {
        if !plot_fp_text {
            return;
        }
        if text.base.text == "${REFERENCE}" && !plot_references {
            return;
        }
        if text.base.text == "${VALUE}" && !plot_values {
            return;
        }
        let footprint = &board.footprints[footprint];
        let shown = shown_text(board, Some(footprint), text, 0);
        let rotation = draw_rotation(&text.base, true);
        if inflate != 0 {
            exact_polys.append_set(&text_to_poly_set(text, &shown, rotation, 0, max_error, ErrorLoc::Outside));
        }
        result.append_set(&text_to_poly_set(text, &shown, rotation, inflate, max_error, ErrorLoc::Outside));
    };
    {
        let _disabler = DisableArcRadiusCorrection::new();
        for (fp_index, footprint) in board.footprints.iter().enumerate() {
            if inflate != 0 {
                transform_pads_to_poly_set(ctx, fp_index, &mut exact_polys, layer, 0, max_error, ErrorLoc::Outside);
            }
            let outlines_before = result.outline_count();
            transform_pads_to_poly_set(ctx, fp_index, &mut result, layer, inflate, max_error, ErrorLoc::Outside);
            if result.outline_count() > outlines_before {
                out.plotted_footprints.insert(fp_index);
            }
            for field in &footprint.fields {
                if field.id == FieldId::Reference && !plot_references {
                    continue;
                }
                if field.id == FieldId::Value && !plot_values {
                    continue;
                }
                if field.text.base.visible && field.text.layer == layer {
                    out.plotted_footprints.insert(fp_index);
                    handle_fp_text_item(&field.text, fp_index, &mut result, &mut exact_polys);
                }
            }
            for item in &footprint.drawings {
                if !item.layer_set().contains(layer) {
                    continue;
                }
                out.plotted_footprints.insert(fp_index);
                match item {
                    Drawing::Text(text) => handle_fp_text_item(text, fp_index, &mut result, &mut exact_polys),
                    _ => {
                        if inflate != 0 {
                            item_to_poly_set(ctx, item, Some(footprint), &mut exact_polys, layer, 0, None);
                        }
                        item_to_poly_set(ctx, item, Some(footprint), &mut result, layer, inflate, None);
                    }
                }
            }
        }
        for track in &board.tracks {
            let (on_layer, clearance) = match track {
                BoardTrack::Via(via) => (via.is_on_layer(layer, board), board.design.solder_mask_expansion),
                BoardTrack::Track(t) => (t.is_on_layer(layer), t.solder_mask_expansion(board)),
            };
            if !on_layer {
                continue;
            }
            if inflate != 0 {
                track_to_polygon(board, track, &mut exact_polys, layer, clearance, max_error, ErrorLoc::Outside);
            }
            track_to_polygon(board, track, &mut result, layer, clearance + inflate, max_error, ErrorLoc::Outside);
        }
        for item in &board.drawings {
            if !item.layer_set().contains(layer) {
                continue;
            }
            match item {
                Drawing::Text(text) => {
                    let shown = shown_text(board, None, text, 0);
                    let rotation = draw_rotation(&text.base, false);
                    if inflate != 0 {
                        exact_polys.append_set(&text_to_poly_set(text, &shown, rotation, 0, max_error, ErrorLoc::Outside));
                    }
                    result.append_set(&text_to_poly_set(text, &shown, rotation, inflate, max_error, ErrorLoc::Outside));
                }
                _ => {
                    if inflate != 0 {
                        item_to_poly_set(ctx, item, None, &mut exact_polys, layer, 0, Some(&settings));
                    }
                    item_to_poly_set(ctx, item, None, &mut result, layer, inflate, Some(&settings));
                }
            }
        }
        for zone in &board.zones {
            if zone.is_rule_area || !zone.layers.contains(layer) {
                continue;
            }
            let mut area = zone.fill_poly_set(layer);
            if inflate != 0 {
                exact_polys.append_set(&area);
            }
            area.inflate(inflate, CornerStrategy::ChamferAllCorners, max_error, false);
            result.append_set(&area);
        }
    }
    result.simplify();
    if inflate != 0 {
        result.deflate(inflate, CornerStrategy::ChamferAllCorners, max_error);
        result.boolean_add(&exact_polys);
    }
    result
}

pub fn plot_solder_mask_layer(out: &mut BoardPlotter, ctx: &PlotBoard, layer_mask: Lset, plot_opt: &PlotParams) {
    if ctx.board.design.solder_mask_min_width == 0 {
        plot_layer(out, ctx, layer_mask, plot_opt);
        return;
    }
    let layer = if layer_mask.contains(B_MASK) { B_MASK } else { F_MASK };
    let mut solder_mask = generate_layer_poly(out, ctx, layer, plot_opt.plot_fp_text, plot_opt.plot_reference, plot_opt.plot_value);
    plot_poly_set(out, ctx, plot_opt, &mut solder_mask, layer);
}

pub fn plot_clipped_silk_layer(out: &mut BoardPlotter, ctx: &PlotBoard, layer_mask: Lset, plot_opt: &PlotParams) {
    let silk_layer = if layer_mask.contains(F_SILKS) { F_SILKS } else { B_SILKS };
    let mask_layer = if layer_mask.contains(F_SILKS) { F_MASK } else { B_MASK };
    let mut silkscreen = generate_layer_poly(out, ctx, silk_layer, plot_opt.plot_fp_text, plot_opt.plot_reference, plot_opt.plot_value);
    let solder_mask = generate_layer_poly(out, ctx, mask_layer, plot_opt.plot_fp_text, plot_opt.plot_reference, plot_opt.plot_value);
    silkscreen.boolean_subtract(&solder_mask);
    plot_poly_set(out, ctx, plot_opt, &mut silkscreen, silk_layer);
}
