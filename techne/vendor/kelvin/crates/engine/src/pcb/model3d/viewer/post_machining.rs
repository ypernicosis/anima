// Port of KiCad 10.0.8 3d-viewer/3d_canvas/create_layer_items.cpp (the counterbore, countersink, backdrill and tertiary drill
// parts of createLayers).

use crate::geom::convert_basic_shapes_to_polygon::transform_circle_to_polygon;
use crate::geom::shape::ErrorLoc;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::pcb::layer::*;
use crate::pcb::pad::Pad;
use crate::pcb::padstack::{PostMachining, PostMachiningMode};
use crate::pcb::track::Via;
use crate::pcb::track::layer_range;
use crate::pcb::track_geom::layer_range_contains;
use crate::pcb::units::ki_round;

use super::board_adapter::BoardAdapter;
use super::layer_items::Layers;
use super::object_2d::Object2d;

pub struct ViaCenter {
    pub center: [f32; 2],
    pub hole_inner_radius: f32,
    pub thickness: f32,
}

fn machined(props: &PostMachining) -> Option<PostMachiningMode> {
    props.mode
}

fn circle(center: [f32; 2], radius: f32) -> Object2d {
    Object2d::FilledCircle { center, radius }
}

fn push_cutout(layers: &mut Layers, mode: PostMachiningMode, front: bool, circle: Object2d) {
    let target = match (mode, front) {
        (PostMachiningMode::Counterbore, true) => &mut layers.front_counterbore_cutouts,
        (PostMachiningMode::Counterbore, false) => &mut layers.back_counterbore_cutouts,
        (PostMachiningMode::Countersink, true) => &mut layers.front_countersink_cutouts,
        (PostMachiningMode::Countersink, false) => &mut layers.back_countersink_cutouts,
    };
    target.push(circle);
}

fn push_polygon(layers: &mut Layers, mode: PostMachiningMode, front: bool) -> &mut ShapePolySet {
    match (mode, front) {
        (PostMachiningMode::Counterbore, true) => &mut layers.front_counterbore_polys,
        (PostMachiningMode::Counterbore, false) => &mut layers.back_counterbore_polys,
        (PostMachiningMode::Countersink, true) => &mut layers.front_countersink_polys,
        (PostMachiningMode::Countersink, false) => &mut layers.back_countersink_polys,
    }
}

impl BoardAdapter {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn via_cutouts(&self, layers: &mut Layers, hole_container: &mut Vec<Object2d>, via: &Via, layer: PcbLayerId, layer_ids: &[PcbLayerId], at: &ViaCenter) {
        let biu = self.biu_to_3d_units;
        let ViaCenter { center, hole_inner_radius, thickness } = *at;
        for (props, front, edge) in [
            (&via.padstack.front_post_machining, true, layer_ids.first().copied()),
            (&via.padstack.back_post_machining, false, layer_ids.last().copied()),
        ] {
            let Some(mode) = machined(props) else { continue };
            let radius = (f64::from(props.size) * biu / 2.0) as f32;
            if radius <= hole_inner_radius {
                continue;
            }
            if Some(layer) == edge {
                push_cutout(layers, mode, front, circle(center, radius));
            }
            hole_container.push(circle(center, radius + thickness));
        }
        for (secondary, kind) in [(&via.padstack.secondary_drill, false), (&via.padstack.tertiary_drill, true)] {
            let radius = (f64::from(secondary.size.x.max(0)) * biu / 2.0) as f32;
            if radius <= hole_inner_radius + thickness {
                continue;
            }
            let (start, end) = (secondary.start, secondary.end);
            let valid = start.0 >= 0 && end.0 >= 0;
            if valid && layer_range_contains(start, end, layer) {
                hole_container.push(circle(center, radius));
            }
            if valid && layer == start {
                if kind {
                    layers.tertiary_drill_cutouts.push(circle(center, radius));
                } else {
                    layers.backdrill_cutouts.push(circle(center, radius));
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn via_polygons(&self, layers: &mut Layers, outer: &mut ShapePolySet, inner: &mut ShapePolySet, via: &Via, layer: PcbLayerId, hole_diameter: i32, hole_outer_radius: i32) {
        let (plating, max_error) = (self.hole_plating_thickness(), self.max_error());
        for (props, front) in [(&via.padstack.front_post_machining, true), (&via.padstack.back_post_machining, false)] {
            let Some(mode) = machined(props) else { continue };
            let radius = props.size / 2;
            if radius <= hole_diameter / 2 {
                continue;
            }
            transform_circle_to_polygon(push_polygon(layers, mode, front), via.pos, radius, max_error, ErrorLoc::Inside);
            transform_circle_to_polygon(outer, via.pos, radius + plating, max_error, ErrorLoc::Inside);
            transform_circle_to_polygon(inner, via.pos, radius, max_error, ErrorLoc::Inside);
        }
        for (secondary, tertiary) in [(&via.padstack.secondary_drill, false), (&via.padstack.tertiary_drill, true)] {
            if secondary.size.x <= 0 {
                continue;
            }
            let radius = secondary.size.x / 2;
            let outer_radius = radius + plating;
            if outer_radius <= hole_outer_radius {
                continue;
            }
            let (start, end) = (secondary.start, secondary.end);
            if start.0 < 0 || end.0 < 0 || !layer_range_contains(start, end, layer) {
                continue;
            }
            transform_circle_to_polygon(outer, via.pos, outer_radius, max_error, ErrorLoc::Inside);
            transform_circle_to_polygon(inner, via.pos, radius, max_error, ErrorLoc::Inside);
            let target = if tertiary { &mut layers.tertiary_drill_polys } else { &mut layers.backdrill_polys };
            transform_circle_to_polygon(target, via.pos, outer_radius, max_error, ErrorLoc::Inside);
        }
    }

    pub(super) fn pad_cutouts(&self, layers: &mut Layers, pad: &Pad) {
        let biu = self.biu_to_3d_units;
        let hole_inner_radius = (f64::from(pad.padstack.drill.size.x + pad.padstack.drill.size.y) / 2.0 * biu) as f32 / 2.0;
        let center = [(f64::from(pad.pos.x) * biu) as f32, (-f64::from(pad.pos.y) * biu) as f32];
        for (props, front) in [(&pad.padstack.front_post_machining, true), (&pad.padstack.back_post_machining, false)] {
            let Some(mode) = machined(props) else { continue };
            let radius = (f64::from(props.size) * 0.5 * biu) as f32;
            if radius > hole_inner_radius {
                push_cutout(layers, mode, front, circle(center, radius));
            }
        }
        let secondary = &pad.padstack.secondary_drill;
        if secondary.size.x > 0 || secondary.size.y > 0 {
            let radius = (f64::from(secondary.size.x + secondary.size.y) * 0.25 * biu) as f32;
            let hole_outer_radius = hole_inner_radius + (f64::from(self.hole_plating_thickness()) * biu) as f32;
            if radius > hole_outer_radius && secondary.start.0 >= 0 && secondary.end.0 >= 0 {
                for backdrill_layer in layer_range(secondary.start, secondary.end, self.copper_layers_count) {
                    layers.layer_hole_map.entry(backdrill_layer).or_default().push(circle(center, radius));
                }
            }
        }
    }

    pub(super) fn pad_polygons(&self, layers: &mut Layers, pad: &Pad, inflate: i32) {
        let max_error = self.max_error();
        let hole_radius = ki_round(f64::from(pad.padstack.drill.size.x + pad.padstack.drill.size.y) / 2.0 / 2.0);
        for (props, front) in [(&pad.padstack.front_post_machining, true), (&pad.padstack.back_post_machining, false)] {
            let Some(mode) = machined(props) else { continue };
            let radius = props.size / 2;
            if radius > hole_radius {
                transform_circle_to_polygon(push_polygon(layers, mode, front), pad.pos, radius, max_error, ErrorLoc::Inside);
            }
        }
        let secondary = &pad.padstack.secondary_drill;
        if secondary.size.x > 0 || secondary.size.y > 0 {
            let radius = (secondary.size.x + secondary.size.y) / 4;
            if radius > hole_radius + inflate && secondary.start.0 >= 0 && secondary.end.0 >= 0 {
                transform_circle_to_polygon(&mut layers.backdrill_polys, pad.pos, radius, max_error, ErrorLoc::Inside);
                for backdrill_layer in layer_range(secondary.start, secondary.end, self.copper_layers_count) {
                    let outer = layers.layer_hole_od_polys.entry(backdrill_layer).or_default();
                    transform_circle_to_polygon(outer, pad.pos, radius, max_error, ErrorLoc::Inside);
                }
            }
        }
    }
}
