// Port of Backplane_KiCad pcbnew/router/pns_pad_entry.h and pns_pad_entry.cpp (pull request 49, commit 82d468cd5cf).
// KiCad 10.0.8 has no such file; docs/deviations.md has the entry.

use crate::geom::direction45::{AngleType, CornerMode, Direction45};
use crate::geom::eda_angle::EdaAngle;
use crate::geom::shape::ShapeRef;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::trigo::rotate_point_d;
use crate::geom::util::ki_round;
use crate::geom::{V2, V2D};

use super::pns_item::{ItemId, ItemRef, ANY_T, SOLID_T};
use super::pns_line::Line;
use super::pns_node::{NodeId, World};
use super::pns_optimizer::CostEstimator;

const FORBIDDEN_CORNERS: i32 = AngleType::Acute as i32 | AngleType::HalfFull as i32 | AngleType::Undefined as i32;

const DEFAULT_MAX_JOIN: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadEntryResult {
    NotAPad,
    AlreadyClean,
    Fixed,
    NotPossible,
}

struct Candidate {
    score: f64,
    prefix: ShapeLineChain,
    join: i32,
}

fn pad_shape<'a>(pad: ItemRef<'a>, layer: i32) -> Option<ShapeRef<'a>> {
    if !pad.of_kind(SOLID_T) {
        return None;
    }
    pad.shape(layer)
}

fn inside_pad(pad: ItemRef<'_>, layer: i32, p: V2) -> bool {
    pad_shape(pad, layer).is_some_and(|shape| shape.collide_point(p, 0, None, None))
}

fn forbidden_corners(chain: &ShapeLineChain) -> i32 {
    let mut count = 0;
    for i in 0..chain.segment_count() - 1 {
        let a = Direction45::from_seg(&chain.csegment(i), false);
        let b = Direction45::from_seg(&chain.csegment(i + 1), false);
        if a.angle(&b) as i32 & FORBIDDEN_CORNERS != 0 {
            count += 1;
        }
    }
    count
}

fn joinable(chain: &ShapeLineChain, index: i32) -> bool {
    if index == chain.point_count() - 1 {
        return true;
    }
    let i = index as usize;
    !chain.is_pt_on_arc(i) || chain.is_arc_start(i) || chain.is_arc_end(i)
}

fn scaled(dir: V2D, length: f64) -> V2 {
    const EPS: f64 = 1e-9;

    if dir.x.abs() < EPS || dir.y.abs() < EPS {
        return V2::new(ki_round(dir.x * length), ki_round(dir.y * length));
    }

    if (dir.x.abs() - dir.y.abs()).abs() < EPS {
        let leg = (length / std::f64::consts::SQRT_2).ceil() as i32;
        return V2::new(if dir.x > 0.0 { leg } else { -leg }, if dir.y > 0.0 { leg } else { -leg });
    }

    V2::new(ki_round(dir.x * length), ki_round(dir.y * length))
}

pub fn applies_to(item: ItemRef<'_>, layer: i32) -> bool {
    item.of_kind(SOLID_T) && pad_shape(item, layer).is_some()
}

pub fn pad_axes(pad: ItemRef<'_>) -> [V2D; 4] {
    let orientation = pad.as_solid().map_or(EdaAngle::degrees(0.0), |solid| solid.orientation).normalized();
    let degrees = orientation.as_degrees();
    let nearest90 = (degrees / 90.0).round() * 90.0;

    let u = if (degrees - nearest90).abs() < 1e-6 {
        let quadrant = ((nearest90 / 90.0).round() as i64) & 3;
        let mut base = V2D::new(1.0, 0.0);
        rotate_point_d(&mut base, EdaAngle::degrees(quadrant as f64 * 90.0));
        V2D::new(base.x.round(), base.y.round())
    } else {
        let mut u = V2D::new(1.0, 0.0);
        rotate_point_d(&mut u, orientation);
        u
    };

    let v = V2D::new(-u.y, u.x);
    [u, v, -u, -v]
}

pub fn distance_to_pad_edge(pad: ItemRef<'_>, layer: i32, from: V2, dir: V2D) -> i32 {
    let Some(shape) = pad_shape(pad, layer) else { return 0 };

    if !shape.collide_point(from, 0, None, None) {
        return 0;
    }

    let bbox = shape.bbox(0);
    let mut hi = bbox.width() as f64 + bbox.height() as f64 + 2.0;
    let mut lo = 0.0;

    while hi - lo > 1.0 {
        let mid = (lo + hi) / 2.0;
        let p = from + scaled(dir, mid);

        if shape.collide_point(p, 0, None, None) {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    hi.ceil() as i32
}

pub fn stub_end(pad: ItemRef<'_>, layer: i32, from: V2, dir: V2D, width: i32) -> V2 {
    let edge = distance_to_pad_edge(pad, layer, from, dir);
    from + scaled(dir, edge as f64 + width.max(1) as f64)
}

pub fn breakouts(pad: ItemRef<'_>, layer: i32, from: V2, width: i32) -> Vec<ShapeLineChain> {
    pad_axes(pad)
        .iter()
        .map(|axis| ShapeLineChain::from_points(&[from, stub_end(pad, layer, from, *axis, width)], false))
        .collect()
}

pub fn is_clean_exit(line: &ShapeLineChain, pad: ItemRef<'_>, layer: i32, width: i32) -> bool {
    if line.segment_count() < 1 || line.is_arc_segment(0) {
        return false;
    }

    let first = line.csegment(0);
    let d = V2D::new((first.b.x - first.a.x) as f64, (first.b.y - first.a.y) as f64);
    let len = d.euclidean_norm();

    if len <= 0.0 {
        return false;
    }

    let t = V2D::new(d.x / len, d.y / len);

    for axis in pad_axes(pad) {
        let dot = t.x * axis.x + t.y * axis.y;
        let cross = t.x * axis.y - t.y * axis.x;

        if dot <= 0.0 || cross.abs() > 5e-4 {
            continue;
        }

        if line.segment_count() == 1 {
            return true;
        }

        let edge = distance_to_pad_edge(pad, layer, first.a, axis);

        if len + 2.0 < edge as f64 + width as f64 / 2.0 {
            return false;
        }

        let a = Direction45::from_seg(&first, false);
        let b = Direction45::from_seg(&line.csegment(1), false);

        return a.angle(&b) as i32 & FORBIDDEN_CORNERS == 0;
    }

    false
}

fn connections(stub_end: V2, pk: V2, corner_mode: CornerMode) -> Vec<ShapeLineChain> {
    if pk == stub_end {
        return vec![ShapeLineChain::from_points(&[stub_end], false)];
    }

    let undefined = Direction45::default();
    let mut out = Vec::new();

    for diag in [false, true] {
        out.push(undefined.build_initial_trace(stub_end, pk, diag, corner_mode));
    }

    let mid = V2::new((stub_end.x + pk.x) / 2, (stub_end.y + pk.y) / 2);

    for diag1 in [false, true] {
        for diag2 in [false, true] {
            let mut c = undefined.build_initial_trace(stub_end, mid, diag1, corner_mode);
            c.append_chain(&undefined.build_initial_trace(mid, pk, diag2, corner_mode));
            out.push(c);
        }
    }

    out
}

pub struct ExitRequest<'a, 'w> {
    pub world: &'a World<'w>,
    pub node: Option<NodeId>,
    pub allow_colliding: bool,
    pub corner_mode: CornerMode,
}

impl ExitRequest<'_, '_> {
    pub fn fix_exit(&self, line: &mut ShapeLineChain, pad_id: ItemId, proto: &Line, max_join: i32) -> PadEntryResult {
        let layer = proto.base.layers.start();
        let width = proto.width();
        let pad = self.world.item(pad_id);

        if !applies_to(pad, layer) || line.point_count() < 2 {
            return PadEntryResult::NotAPad;
        }

        let a = line.cpoint(0);

        if !inside_pad(pad, layer, a) {
            return PadEntryResult::NotAPad;
        }

        if is_clean_exit(line, pad, layer, width) {
            return PadEntryResult::AlreadyClean;
        }

        let n = line.point_count();
        let max_join = max_join.min(n - 1);

        let mut rest_length = vec![0.0; n as usize];
        for i in (0..n - 1).rev() {
            rest_length[i as usize] = rest_length[i as usize + 1] + line.csegment(i).length() as f64;
        }

        let mut candidates: Vec<Candidate> = Vec::new();

        for axis in pad_axes(pad) {
            let end = stub_end(pad, layer, a, axis, width);

            for k in 1..=max_join {
                if !joinable(line, k) {
                    continue;
                }

                let pk = line.cpoint(k);

                if inside_pad(pad, layer, pk) {
                    continue;
                }

                for connection in connections(end, pk, self.corner_mode) {
                    let mut prefix = ShapeLineChain::from_points(&[a, end], false);
                    prefix.append_chain(&connection);
                    prefix.simplify(0);

                    if prefix.segment_count() < 1 || prefix.clast_point() != pk {
                        continue;
                    }

                    let mut local = prefix.clone();

                    if k + 1 < n {
                        local.append(line.cpoint(k + 1), false);
                    }

                    if forbidden_corners(&local) != 0 {
                        continue;
                    }

                    if !is_clean_exit(&local, pad, layer, width) {
                        continue;
                    }

                    let score = prefix.length() as f64
                        + rest_length[k as usize]
                        + CostEstimator::corner_cost_chain(&local) as f64 * width.max(1) as f64 / 5.0;

                    candidates.push(Candidate { score, prefix, join: k });
                }
            }
        }

        if candidates.is_empty() {
            return PadEntryResult::NotPossible;
        }

        candidates.sort_by(|a, b| a.score.total_cmp(&b.score));

        let picked = match self.node {
            None => candidates.first(),
            Some(node) => {
                let free = candidates.iter().find(|c| {
                    let probe = Line::from_base(proto, c.prefix.clone());
                    self.world.check_colliding(node, ItemRef::from(&probe), ANY_T).is_none()
                });
                free.or(if self.allow_colliding { candidates.first() } else { None })
            }
        };

        let Some(picked) = picked else { return PadEntryResult::NotPossible };

        let mut result = picked.prefix.clone();

        if picked.join < n - 1 {
            result.append_chain(&line.slice(picked.join, -1));
        }

        *line = result;
        PadEntryResult::Fixed
    }

    pub fn enforce(&self, line: &mut Line, start_pad: Option<ItemId>, end_pad: Option<ItemId>) -> bool {
        if line.point_count() < 2 {
            return false;
        }

        let proto = line.clone();
        let layer = proto.base.layers.start();
        let mut changed = false;
        let mut start_clean = false;
        let mut shape = line.line.clone();

        if let Some(start) = start_pad.filter(|id| applies_to(self.world.item(*id), layer)) {
            let result = self.fix_exit(&mut shape, start, &proto, DEFAULT_MAX_JOIN);
            changed |= result == PadEntryResult::Fixed;
            start_clean = matches!(result, PadEntryResult::Fixed | PadEntryResult::AlreadyClean);
        }

        if let Some(end) = end_pad.filter(|id| Some(*id) != start_pad && applies_to(self.world.item(*id), layer)) {
            let mut reversed = shape.reverse();
            let max_join = if start_clean { 3.min(reversed.point_count() - 2) } else { DEFAULT_MAX_JOIN };

            if max_join >= 1 && self.fix_exit(&mut reversed, end, &proto, max_join) == PadEntryResult::Fixed {
                shape = reversed.reverse();
                changed = true;
            }
        }

        if changed {
            line.set_shape(shape);
        }

        changed
    }
}
