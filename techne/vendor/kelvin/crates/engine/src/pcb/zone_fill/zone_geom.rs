// Port of KiCad 10.0.8 pcbnew/zone.cpp: HigherPriority, GetInteractingZones, BuildSmoothedPoly,
// TransformSmoothedOutlineToPolygon and TransformShapeToPolygon.

use crate::geom::corner_strategy::CornerStrategy;
use crate::geom::shape::{ErrorLoc, ShapeRef};
use crate::geom::shape_poly_set::ShapePolySet;

use super::super::layer::PcbLayerId;
use super::super::units::mm_to_iu;
use super::super::zone::{CornerSmoothing, TeardropType, Zone};
use super::Filler;

fn teardrop_rank(kind: TeardropType) -> i32 {
    match kind {
        TeardropType::None => 0,
        TeardropType::Unspecified => 1,
        TeardropType::ViaPad => 2,
        TeardropType::TrackEnd => 3,
    }
}

pub fn higher_priority(a: &Zone, b: &Zone) -> bool {
    if (a.teardrop_type == TeardropType::None) ^ (b.teardrop_type == TeardropType::None) {
        return teardrop_rank(a.teardrop_type) > teardrop_rank(b.teardrop_type);
    }
    if a.priority != b.priority {
        return a.priority > b.priority;
    }
    a.uuid > b.uuid
}

fn flattened(filler: &Filler, zone: usize) -> ShapePolySet {
    let mut poly = filler.zones[zone].outline().clone_drop_triangulation();
    poly.clear_arcs();
    poly
}

impl Filler<'_> {
    pub(super) fn interacting_zones(&self, zone: usize, layer: PcbLayerId) -> (Vec<usize>, Vec<usize>) {
        let this = &self.zones[zone];
        let mut bbox = this.bbox;
        bbox.inflate_by(mm_to_iu(0.001));
        let (mut same_net, mut other_net) = (Vec::new(), Vec::new());
        for candidate in 0..self.board().zones.len() {
            if candidate == zone {
                continue;
            }
            let info = &self.zones[candidate];
            if !info.zone.layers.contains(layer) || info.zone.is_rule_area || info.zone.teardrop_type != TeardropType::None {
                continue;
            }
            if !info.bbox.intersects(&bbox) {
                continue;
            }
            if info.zone.net == this.zone.net {
                if this.outline().collide_shape(ShapeRef::PolySet(info.outline()), 0, None, None) {
                    same_net.push(candidate);
                }
            } else {
                other_net.push(candidate);
            }
        }
        (same_net, other_net)
    }

    pub(super) fn build_smoothed_poly(
        &self,
        zone: usize,
        layer: PcbLayerId,
        board_outline: Option<&ShapePolySet>,
        with_apron: bool,
    ) -> Option<(ShapePolySet, Option<ShapePolySet>)> {
        let z = self.zones[zone].zone;
        if z.total_vertices() <= 2 {
            return None;
        }
        let flat = flattened(self, zone);
        if z.is_rule_area {
            return Some((flat, with_apron.then(ShapePolySet::new)));
        }
        let keep_external_fillets = self.expr.design.zone_keep_external_fillets;
        let smooth_requested = z.corner_smoothing != CornerSmoothing::None && z.teardrop_type == TeardropType::None;
        let max_error = self.max_error;
        let smooth = |poly: &mut ShapePolySet| {
            if !smooth_requested {
                return;
            }
            match z.corner_smoothing {
                CornerSmoothing::Chamfer => *poly = poly.chamfer(z.corner_radius),
                CornerSmoothing::Fillet => *poly = poly.fillet(z.corner_radius, max_error),
                CornerSmoothing::None => {}
            }
        };
        let mut with_fillets = None;
        if keep_external_fillets && smooth_requested {
            let mut poly = flat.clone();
            smooth(&mut poly);
            poly.boolean_add(&flat);
            with_fillets = Some(poly);
        }
        let max_extents = with_fillets.as_ref().unwrap_or(&flat);
        let mut smoothed = flat.clone();

        let (same_net, other_net) = self.interacting_zones(zone, layer);
        for &same in &same_net {
            let same_info = &self.zones[same];
            let same_poly = flattened(self, same);
            let mut diff_net_poly = ShapePolySet::new();
            for &diff in &other_net {
                let diff_info = &self.zones[diff];
                if higher_priority(diff_info.zone, same_info.zone) && diff_info.bbox.intersects(&same_info.bbox) {
                    diff_net_poly.boolean_add(&flattened(self, diff));
                }
            }
            let mut isolated = false;
            if diff_net_poly.outline_count() > 0 {
                let mut this_poly = flat.clone();
                this_poly.boolean_subtract(&diff_net_poly);
                isolated = this_poly.outline_count() == 0;
            }
            if !isolated {
                smoothed.boolean_add(&same_poly);
            }
        }
        if let Some(outline) = board_outline {
            let mut outline = outline.clone_drop_triangulation();
            outline.clear_arcs();
            smoothed.boolean_intersection(&outline);
        }
        let with_same_net_zones = smoothed.clone_drop_triangulation();
        smooth(&mut smoothed);
        let apron = with_apron.then(|| {
            let mut poly = max_extents.clone_drop_triangulation();
            poly.inflate(z.min_thickness, CornerStrategy::RoundAllCorners, max_error, false);
            if !keep_external_fillets {
                poly.boolean_intersection(&with_same_net_zones);
            }
            let mut apron = smoothed.clone();
            apron.boolean_intersection(&poly);
            apron
        });
        smoothed.boolean_intersection(max_extents);
        Some((smoothed, apron))
    }

    pub(super) fn transform_smoothed_outline_to_polygon(&self, zone: usize, buffer: &mut ShapePolySet, clearance: i32, error_loc: ErrorLoc) {
        self.transform_smoothed_outline_with_board_outline(zone, buffer, clearance, error_loc, None);
    }

    pub(super) fn transform_smoothed_outline_with_board_outline(&self, zone: usize, buffer: &mut ShapePolySet, mut clearance: i32, error_loc: ErrorLoc, board_outline: Option<&ShapePolySet>) {
        let z = self.zones[zone].zone;
        let Some((mut poly, _)) = self.build_smoothed_poly(zone, z.first_layer(), board_outline, false) else { return };
        if clearance != 0 {
            if error_loc == ErrorLoc::Outside {
                clearance += self.max_error;
            }
            poly.inflate(clearance, CornerStrategy::RoundAllCorners, self.max_error, false);
        }
        poly.fracture(true);
        buffer.append_set(&poly);
    }

    pub(super) fn transform_zone_to_polygon(&self, zone: usize, buffer: &mut ShapePolySet, layer: PcbLayerId, clearance: i32, error_loc: ErrorLoc) {
        let Some(fill) = self.live_fill(zone, layer) else { return };
        zone_fill_to_polygon(&fill, buffer, clearance, error_loc, self.max_error, self.memo);
    }
}

pub(super) fn zone_fill_to_polygon(fill: &ShapePolySet, buffer: &mut ShapePolySet, mut clearance: i32, error_loc: ErrorLoc, max_error: i32, memo: Option<&crate::geom::memo::Memo>) {
    if clearance == 0 {
        buffer.append_set(fill);
        return;
    }
    let mut temp = fill.clone_drop_triangulation();
    if clearance > 0 || error_loc == ErrorLoc::Outside {
        if error_loc == ErrorLoc::Outside {
            clearance += max_error;
        }
        super::memo::inflate_with_linked_holes(memo, &mut temp, clearance, max_error);
    }
    buffer.append_set(&temp);
}
