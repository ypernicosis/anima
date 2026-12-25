use crate::geom::V2;
use crate::geom::box2::Box2I;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::pcb::units::mm_to_iu;

use super::outline::{Prepared, first_beyond, outer_edge, rectangle_set};
use super::{Placement, Problem, Side, Spec, Tab, Weight};

const SIDES: [Side; 4] = [Side::Right, Side::Bottom, Side::Left, Side::Top];
const STEP: i32 = 500_000;
const OVERLAP: i32 = 50_000;

impl Side {
    pub(super) fn sideways(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }

    pub(super) fn outward(self) -> i32 {
        if matches!(self, Side::Left | Side::Top) { -1 } else { 1 }
    }

    pub(super) fn opposite(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
            Side::Top => Side::Bottom,
            Side::Bottom => Side::Top,
        }
    }

    pub(super) fn point(self, along: i32, across: i32) -> V2 {
        if self.sideways() { V2::new(across, along) } else { V2::new(along, across) }
    }
}

struct Solid {
    board: Option<usize>,
    shape: ShapePolySet,
}

struct Found {
    tab: Tab,
    blocked: Option<String>,
    omitted: usize,
}

struct Layout<'a> {
    placements: &'a [Placement],
    prepared: &'a [Prepared],
    solids: Vec<Solid>,
    spec: &'a Spec,
    pitch: i32,
    clearance: i32,
    web: i32,
}

pub(super) fn bite_zone(side: Side, along: i32, edge: i32, spec: &Spec, clearance: i32) -> Box2I {
    let half = spec.tab_width / 2 + spec.bite_drill / 2;
    let depth = spec.bite_drill / 2 + clearance;
    let (inner, outer) = (edge - side.outward() * depth, edge + side.outward() * spec.gap);
    Box2I::by_corners(side.point(along - half, inner), side.point(along + half, outer))
}

impl Layout<'_> {
    fn blocked(&self, board: usize, side: Side, along: i32, edge: i32) -> Option<String> {
        let placement = &self.placements[board];
        let zone = bite_zone(side, along, edge, self.spec, self.clearance);
        let found = self.prepared[placement.source].blocking(placement.turn, &zone, false);
        found.first().map(|label| format!("{label} on board {}", board + 1))
    }

    fn at(&self, board: usize, side: Side, along: i32) -> Option<Found> {
        let outline = &self.placements[board].outline;
        let half = self.spec.tab_width / 2;
        let samples = [along - half + 10_000, along, along + half - 10_000];
        let mut edges = Vec::new();
        for sample in samples {
            edges.push(outer_edge(outline, side, sample)?);
        }
        let out = side.outward();
        let (low, high) = (*edges.iter().min()?, *edges.iter().max()?);
        if high - low > mm_to_iu(1.0) {
            return None;
        }
        let longest = 3 * self.spec.gap + mm_to_iu(3.0);
        let mut target: Option<Option<usize>> = None;
        let mut far: Option<i32> = None;
        for (sample, &edge) in samples.iter().zip(&edges) {
            let nearest = self
                .solids
                .iter()
                .filter(|solid| solid.board != Some(board))
                .filter_map(|solid| Some((solid.board, first_beyond(&solid.shape, side, *sample, edge)?)))
                .min_by_key(|&(_, hit)| (hit - edge) * out)?;
            let (other, hit) = nearest;
            if (hit - edge) * out > longest || target.is_some_and(|known| known != other) {
                return None;
            }
            target = Some(other);
            far = Some(far.map_or(hit, |known| if (hit - known) * out > 0 { hit } else { known }));
        }
        let other = target?;
        if other.is_some() && matches!(side, Side::Left | Side::Top) {
            return None;
        }
        let near = if out > 0 { low } else { high };
        let rect = Box2I::by_corners(side.point(along - half, near - out * OVERLAP), side.point(along + half, far? + out * OVERLAP));
        let mut bites = self.bites(board, side, along)?;
        let mut omitted = self.clear_of_drills(board, &mut bites);
        let mut blocked = self.blocked(board, side, along, edges[1]);
        if let Some(neighbour) = other {
            let facing = side.opposite();
            let mut facing_bites = self.bites(neighbour, facing, along)?;
            omitted += self.clear_of_drills(neighbour, &mut facing_bites);
            bites.extend(facing_bites);
            let edge = outer_edge(&self.placements[neighbour].outline, facing, along)?;
            blocked = blocked.or_else(|| self.blocked(neighbour, facing, along, edge));
        }
        Some(Found { tab: Tab { board, other, side, rect, bites }, blocked, omitted })
    }

    fn clear_of_drills(&self, board: usize, bites: &mut Vec<V2>) -> usize {
        let placement = &self.placements[board];
        let before = bites.len();
        let reach = self.spec.bite_drill / 2 + self.web;
        bites.retain(|&bite| !self.prepared[placement.source].drilled_within(placement.turn, bite, reach));
        before - bites.len()
    }

    fn bites(&self, board: usize, side: Side, along: i32) -> Option<Vec<V2>> {
        let count = self.spec.tab_width / self.pitch + 1;
        (0..count)
            .map(|index| {
                let at = along + (2 * index - (count - 1)) * self.pitch / 2;
                let inward = at.clamp(along - self.spec.tab_width / 2 + 1_000, along + self.spec.tab_width / 2 - 1_000);
                outer_edge(&self.placements[board].outline, side, inward).map(|edge| side.point(at, edge))
            })
            .collect()
    }
}

pub(super) fn place(placements: &[Placement], prepared: &[Prepared], frame: &[Box2I], spec: &Spec, pitch: i32, clearance: i32, web: i32, problems: &mut Vec<Problem>) -> Vec<Tab> {
    let solids = placements
        .iter()
        .enumerate()
        .map(|(index, placement)| Solid { board: Some(index), shape: placement.outline.clone() })
        .chain(frame.iter().map(|rect| Solid { board: None, shape: rectangle_set(rect) }))
        .collect();
    let layout = Layout { placements, prepared, solids, spec, pitch, clearance, web };
    let mut tabs = Vec::new();
    for (board, placement) in placements.iter().enumerate() {
        for side in SIDES {
            let bbox = placement.bbox;
            let (from, to) = if side.sideways() { (bbox.top(), bbox.bottom()) } else { (bbox.left(), bbox.right()) };
            let length = to - from;
            let width = spec.tab_width;
            if length < width {
                continue;
            }
            let count = (spec.tabs_per_side as i32).min((length / (width + mm_to_iu(2.0))).max(1));
            let mut chosen: Vec<i32> = Vec::new();
            for index in 0..count {
                let ideal = from + (i64::from(length) * i64::from(index + 1) / i64::from(count + 1)) as i32;
                let window = length / (2 * (count + 1));
                let offsets = (0..=window / STEP).flat_map(|step| if step == 0 { vec![0] } else { vec![step * STEP, -step * STEP] });
                let mut fallback: Option<(i32, Found)> = None;
                let mut clean = None;
                for along in offsets.map(|offset| ideal + offset) {
                    if along - width / 2 < from || along + width / 2 > to || chosen.iter().any(|&taken| (along - taken).abs() < width + mm_to_iu(1.0)) {
                        continue;
                    }
                    let Some(found) = layout.at(board, side, along) else { continue };
                    if found.blocked.is_none() && found.omitted == 0 {
                        clean = Some((along, found));
                        break;
                    }
                    if fallback.as_ref().is_none_or(|(_, known)| found.omitted < known.omitted) {
                        fallback = Some((along, found));
                    }
                }
                let Some((along, found)) = clean.or(fallback) else { continue };
                chosen.push(along);
                if let Some(what) = &found.blocked {
                    problems.push(Problem { weight: Weight::Warn, text: format!("a tab lies against {what}"), at: Some(found.tab.rect.center()) });
                }
                if found.omitted > 0 {
                    let holes = if found.omitted == 1 { "hole" } else { "holes" };
                    problems.push(Problem { weight: Weight::Warn, text: format!("{} mouse-bite {holes} left out beside a drilled hole on board {}", found.omitted, board + 1), at: Some(found.tab.rect.center()) });
                }
                tabs.push(found.tab);
            }
        }
    }
    tabs
}
