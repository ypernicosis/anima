// Port of KiCad 10.0.8 pcbnew/tools/pad_tool.cpp (EditPad, explodePad, RecombinePad) and pcbnew/pad.cpp (PAD::Recombine),
// on a library footprint.

use std::collections::HashSet;

use crate::geom::shape::ErrorLoc;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;
use crate::kiid::Kiid;
use crate::pcb::footprint::Footprint;
use crate::pcb::item::Drawing;
use crate::pcb::layer::{B_CU, F_CU, PcbLayerId};
use crate::pcb::pad::Pad;
use crate::pcb::padstack::{PadShape, Primitive};
use crate::pcb::polyline::file_poly;
use crate::pcb::shape::{FillType, LineStyle, Shape, ShapeType, Stroke};
use crate::pcb::units::mm_to_iu;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::design::DocId;
use super::super::CommandError;
use super::{children_document, modify_footprint};
use crate::pcb::footprint_editor::holder_board;

const ZONE_THERMAL_RELIEF_COPPER_WIDTH_MM: f64 = 0.5;

pub(in super::super) const EXPLODE_PAD: CommandDef = CommandDef {
    name: "footprint.explode_pad",
    effects: &[],
    title: "Edit pad as graphic shapes",
    description: "Ungroups a custom-shaped pad of a library footprint for editing, as KiCad's Edit Pad as Graphic Shapes \
                  does: each primitive of the pad becomes a graphic shape of the footprint on the pad's first layer \
                  (front copper, else back copper, else the first layer of the pad), turned and moved to the pad; the \
                  pad keeps its anchor shape and loses its primitives. A pad that is not custom is left as it is.",
    args: &[ArgDef::new("id", ArgKind::Id, "The pad.").required()],
    kicad_actions: &["pcbnew.PadTool.explodePad"],
    run: explode_pad,
};

pub(in super::super) const RECOMBINE_PAD: CommandDef = CommandDef {
    name: "footprint.recombine_pad",
    effects: &[],
    title: "Finish pad edit",
    description: "Regroups the graphic shapes of a library footprint that touch a pad into the pad, as KiCad's Finish \
                  Pad Edit does: the pad becomes a custom-shaped pad (a pad that is neither round nor rectangular \
                  keeps its outline as a polygon primitive on a round anchor), each touching shape becomes a \
                  primitive and leaves the footprint, with the shapes that equal it.",
    args: &[ArgDef::new("id", ArgKind::Id, "The pad.").required()],
    kicad_actions: &["pcbnew.PadTool.recombinePad"],
    run: recombine_pad,
};

fn edit_layer(pad: &Pad) -> PcbLayerId {
    if pad.is_on_layer(F_CU) {
        F_CU
    } else if pad.is_on_layer(B_CU) {
        B_CU
    } else {
        pad.padstack.layer_set.ui_order().first().copied().unwrap_or(F_CU)
    }
}

fn pad_index(footprint: &Footprint, id: Kiid) -> Result<usize, CommandError> {
    footprint.pads.iter().position(|pad| pad.uuid == id).ok_or_else(|| CommandError::Refused(format!("{id} is not a pad")))
}

pub(super) fn max_error(commit: &Commit, doc: DocId) -> i32 {
    let design = commit.design();
    let original = design.library_footprint(doc).on_disk.as_ref().map(|(_, saved)| saved.clone());
    holder_board(design.footprint(doc), original.as_ref(), &design.footprint_editor.settings).design.max_error
}

fn explode_pad(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let id = args.id("id");
    let doc = children_document(commit.design(), &[id])?;
    let error = max_error(commit, doc);
    modify_footprint(commit, doc, |footprint| {
        let index = pad_index(footprint, id)?;
        let layer = edit_layer(&footprint.pads[index]);
        let pad = &mut footprint.pads[index];
        pad.entered = true;
        if pad.shape(F_CU) != PadShape::Custom {
            return Ok(());
        }
        let orientation = pad.padstack.orientation;
        let shape_pos = pad.shape_pos(F_CU);
        let spoke_width = pad.padstack.copper_layer(F_CU).thermal_spoke_width;
        let primitives = pad.padstack.copper_layer(F_CU).custom_shapes.clone();
        let shapes: Vec<Shape> = primitives
            .into_iter()
            .map(|primitive| {
                let mut shape = primitive.shape;
                shape.uuid = Kiid::random();
                shape.base.proxy_item = primitive.proxy;
                shape.base.rotate(V2::ZERO, orientation, error);
                shape.base.move_by(shape_pos);
                shape.set_layer(layer);
                if shape.base.proxy_item && shape.base.shape == ShapeType::Segment {
                    shape.base.stroke.width = spoke_width.unwrap_or_else(|| mm_to_iu(ZONE_THERMAL_RELIEF_COPPER_WIDTH_MM));
                }
                shape
            })
            .collect();
        let props = pad.padstack.copper_layer_mut(F_CU);
        props.shape.shape = props.shape.anchor_shape;
        props.custom_shapes.clear();
        footprint.drawings.extend(shapes.into_iter().map(Drawing::Shape));
        Ok(())
    })
}

fn next_shape(footprint: &Footprint, pad: &Pad, skip: &HashSet<usize>, layer: PcbLayerId, error: i32) -> Option<usize> {
    let mut pad_poly = ShapePolySet::new();
    pad.transform_shape_to_polygon(&mut pad_poly, layer, 0, error, ErrorLoc::Inside, error);
    for (index, drawing) in footprint.drawings.iter().enumerate() {
        let Drawing::Shape(shape) = drawing else { continue };
        if skip.contains(&index) || shape.layer != layer {
            continue;
        }
        if shape.base.proxy_item {
            return Some(index);
        }
        let mut draw_poly = ShapePolySet::new();
        shape.base.transform_shape_to_polygon(&mut draw_poly, 0, error, ErrorLoc::Inside, false);
        draw_poly.boolean_intersection(&pad_poly);
        if !draw_poly.is_empty() {
            return Some(index);
        }
    }
    None
}

fn matching_shapes(footprint: &Footprint, pad: &Pad, skip: &HashSet<usize>, shape: &Shape) -> Vec<usize> {
    footprint
        .drawings
        .iter()
        .enumerate()
        .filter_map(|(index, drawing)| match drawing {
            Drawing::Shape(other) if !skip.contains(&index) && pad.padstack.layer_set.contains(other.layer) && shape.base.compare(&other.base) == 0 => Some(index),
            _ => None,
        })
        .collect()
}

fn recombine_pad(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let id = args.id("id");
    let doc = children_document(commit.design(), &[id])?;
    let error = max_error(commit, doc);
    modify_footprint(commit, doc, |footprint| {
        let index = pad_index(footprint, id)?;
        recombine(footprint, index, error, false);
        Ok(())
    })
}

pub struct RecombinePlan {
    pub pad: Pad,
    pub merged: Vec<usize>,
    pub added: Vec<usize>,
}

pub fn plan_recombine(footprint: &Footprint, index: usize, error: i32, dry_run: bool) -> RecombinePlan {
    let mut pad = footprint.pads[index].clone();
    let layer = edit_layer(&pad);
    let original_shape = pad.shape(layer);
    let mut skip: HashSet<usize> = HashSet::new();
    if !dry_run && next_shape(footprint, &pad, &skip, layer, error).is_some() && original_shape != PadShape::Custom {
        if matches!(original_shape, PadShape::Circle | PadShape::Rectangle) {
            let props = &mut pad.padstack.copper_layer_mut(layer).shape;
            props.anchor_shape = original_shape;
            props.shape = PadShape::Custom;
        } else {
            let mut existing = ShapePolySet::new();
            pad.transform_shape_to_polygon(&mut existing, layer, 0, error, ErrorLoc::Inside, error);
            let size = pad.padstack.copper_layer(layer).shape.size;
            let min_extent = size.x.min(size.y);
            let props = &mut pad.padstack.copper_layer_mut(layer).shape;
            props.anchor_shape = PadShape::Circle;
            props.size = V2::new(min_extent, min_extent);
            props.shape = PadShape::Custom;
            let mut shape = Shape::new(ShapeType::Poly);
            shape.base.fill = FillType::FilledShape;
            shape.base.stroke = Stroke::new(0, LineStyle::Solid);
            shape.base.poly = file_poly(&existing);
            shape.base.move_by(V2::ZERO - pad.shape_pos(layer));
            shape.base.rotate(V2::ZERO, -pad.padstack.orientation, error);
            pad.padstack.copper_layer_mut(layer).custom_shapes.push(Primitive { shape, proxy: false });
        }
    }
    let mut merged: Vec<usize> = Vec::new();
    let mut added: Vec<usize> = Vec::new();
    while let Some(next) = next_shape(footprint, &pad, &skip, layer, error) {
        skip.insert(next);
        merged.push(next);
        added.push(next);
        let Drawing::Shape(found) = &footprint.drawings[next] else { unreachable!("next_shape returns shapes") };
        if !dry_run {
            let mut primitive = found.clone();
            primitive.uuid = Kiid::random();
            if primitive.base.is_any_fill() {
                primitive.base.fill = FillType::FilledShape;
            }
            primitive.base.move_by(V2::ZERO - pad.shape_pos(layer));
            primitive.base.rotate(V2::ZERO, -pad.padstack.orientation, error);
            let proxy = primitive.base.proxy_item;
            pad.padstack.copper_layer_mut(layer).custom_shapes.push(Primitive { shape: primitive, proxy });
        }
        for other in matching_shapes(footprint, &pad, &skip, found) {
            skip.insert(other);
            merged.push(other);
        }
    }
    if !dry_run {
        pad.entered = false;
    }
    RecombinePlan { pad, merged, added }
}

pub(super) fn recombine(footprint: &mut Footprint, index: usize, error: i32, dry_run: bool) -> Vec<Kiid> {
    let plan = plan_recombine(footprint, index, error, dry_run);
    let shape_ids: Vec<Kiid> = plan.merged.iter().filter_map(|&position| if let Drawing::Shape(shape) = &footprint.drawings[position] { Some(shape.uuid) } else { None }).collect();
    if dry_run {
        return shape_ids;
    }
    let removed: HashSet<Kiid> = shape_ids.iter().copied().collect();
    for group in &mut footprint.groups {
        group.members.retain(|member| !removed.contains(member));
    }
    let mut position = 0;
    footprint.drawings.retain(|_| {
        let keep = !plan.merged.contains(&position);
        position += 1;
        keep
    });
    footprint.pads[index] = plan.pad;
    shape_ids
}
