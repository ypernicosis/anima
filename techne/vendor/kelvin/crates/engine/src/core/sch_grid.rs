// Port of KiCad 10.0.8 eeschema/tools/ee_grid_helper.cpp (GetGridSize for the default grid settings of
// common/settings/app_settings.cpp, GetItemGrid, BestSnapAnchor, computeAnchors, nearestAnchor) and
// common/tool/grid_helper.cpp (Align, computeNearest), for a view that shows every item, has its grid origin at zero,
// and draws no construction lines.

use crate::core::ReadScope;
use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::geom::box2::Box2I;
use crate::geom::trigo::test_segment_hit;
use crate::geom::vector2d::V2D;
use crate::action::grid_helper::GridHelper;
use crate::geom::{V2, V2L};
use crate::kiid::Kiid;
use crate::sch::LibSymbol;
use crate::sch::format::mils_to_iu;
use crate::sch::screen::SchItem;
use crate::sch::wires;

use super::args::{ArgDef, ArgKind, Args, schematic_document_arg};
use super::queries::QueryDef;
use super::sch_create::point_iu;
use super::sch_edit::{Work, grid};
use super::{CommandError, Engine};

const SNAP_RANGE: f64 = 55.0;

pub(super) const GRID_SNAP: QueryDef = QueryDef {
    name: "grid.snap",
    effects: &[],
    scope: ReadScope::Any,
    title: "Snap a point",
    description: "The point that KiCad's cursor snaps to at a point of a schematic document, for an item that uses the \
                  given grid. With grid snapping, the nearest grid point (connectable items and wires on 50 mils, text \
                  on 10 mils, graphics on the current 50 mil grid). Without it, the nearest connection point of a \
                  connectable item within 55 mils, if the grid is not the graphics grid, or else the point itself. \
                  Returns `at`, the grid size, what the point snapped to, and the item of a connection point.",
    args: &[
        ArgDef::new("document", ArgKind::Text, "The schematic document, as summary names it; leave it out when the design has one."),
        ArgDef::new("at", ArgKind::Point, "The point in nanometres, a multiple of 100.").required(),
        ArgDef::new("grid", ArgKind::Text, "The grid of the item that the point places or moves.")
            .values(&["connectable", "wires", "text", "graphics"])
            .default("\"connectable\""),
        ArgDef::new("snap_to_grid", ArgKind::Bool, "KiCad's grid snapping setting.").default("true"),
        ArgDef::new("grid_current", ArgKind::Length, "The size of the current grid in nanometres; by default 50 mils."),
        ArgDef::new("grid_connectable", ArgKind::Length, "The size of the grid of connectable items in nanometres; by default 50 mils."),
        ArgDef::new("grid_wires", ArgKind::Length, "The size of the grid of wires in nanometres; by default 50 mils."),
        ArgDef::new("grid_text", ArgKind::Length, "The size of the grid of text in nanometres; by default 10 mils."),
        ArgDef::new("grid_graphics", ArgKind::Length, "The size of the grid of graphics in nanometres; by default the current grid."),
        ArgDef::new("skip", ArgKind::Ids, "Uuids of items whose anchors snap ignores; the largest of their grids replaces grid. Omitted: nothing is skipped."),
    ],
    run: grid_snap,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Grid {
    Current,
    Connectable,
    Wires,
    Text,
    Graphics,
}

pub(super) fn grid_size(kind: Grid) -> i32 {
    match kind {
        Grid::Connectable | Grid::Wires => mils_to_iu(50.0),
        Grid::Text => mils_to_iu(10.0),
        Grid::Current | Grid::Graphics => grid(),
    }
}

pub(super) struct GridSizes {
    current: i32,
    connectable: i32,
    wires: i32,
    text: i32,
    graphics: i32,
}

impl GridSizes {
    pub(super) fn of(args: &Args) -> GridSizes {
        let size = |name: &str, default: i32| args.opt_length(name).map_or(default, |nanometres| (f64::from(nanometres) / 100.0).round() as i32);
        let current = size("grid_current", grid());
        GridSizes { current, connectable: size("grid_connectable", grid_size(Grid::Connectable)), wires: size("grid_wires", grid_size(Grid::Wires)), text: size("grid_text", grid_size(Grid::Text)), graphics: size("grid_graphics", current) }
    }

    pub(super) fn of_kind(&self, kind: Grid) -> i32 {
        match kind {
            Grid::Current => self.current,
            Grid::Connectable => self.connectable,
            Grid::Wires => self.wires,
            Grid::Text => self.text,
            Grid::Graphics => self.graphics,
        }
    }
}

pub(super) fn item_grid(work: &Work, item: &SchItem) -> Grid {
    match item {
        SchItem::Symbol(_) | SchItem::Sheet(_) | SchItem::NoConnect(_) | SchItem::Label(_) | SchItem::RuleArea(_) => Grid::Connectable,
        SchItem::Text(_) => Grid::Text,
        SchItem::Shape(_) | SchItem::TextBox(_) | SchItem::Bitmap(_) => Grid::Graphics,
        SchItem::Junction(_) | SchItem::BusEntry(_) => Grid::Wires,
        SchItem::Line(_) if wires::is_connectable(item) => Grid::Wires,
        SchItem::Line(_) => Grid::Graphics,
        SchItem::Group(group) => {
            let members: Vec<SchItem> = group.members.iter().filter_map(|&member| work.get(member)).collect();
            let Some(first) = members.first() else { return Grid::Current };
            let mut kind = item_grid(work, first);
            for member in &members {
                let member_kind = item_grid(work, member);
                if grid_size(member_kind) > grid_size(kind) {
                    kind = member_kind;
                }
            }
            kind
        }
        SchItem::Table(_) => Grid::Current,
    }
}

pub(super) fn align(point: V2, size: i32, use_grid: bool) -> V2 {
    let grid = V2D::new(f64::from(size), f64::from(size));
    GridHelper { manual_grid: grid, enable_grid: use_grid, ..GridHelper::default() }.align(point)
}

fn compute_anchors(
    item: &SchItem,
    work: &Work,
    lib_symbols: &BTreeMap<String, LibSymbol>,
    reference: V2,
    use_grid: bool,
    current_grid: i32,
    anchors: &mut Vec<(V2, Kiid)>,
) {
    let anchored = match item {
        SchItem::Group(group) => {
            for member in group.members.iter().filter_map(|&member| work.get(member)) {
                compute_anchors(&member, work, lib_symbols, reference, use_grid, current_grid, anchors);
            }
            false
        }
        SchItem::Line(_) => wires::is_connectable(item),
        SchItem::Symbol(_) | SchItem::Sheet(_) | SchItem::Junction(_) | SchItem::NoConnect(_) | SchItem::Label(_) | SchItem::BusEntry(_) => true,
        _ => false,
    };
    if !anchored {
        return;
    }
    for point in wires::connection_points(item, lib_symbols) {
        anchors.push((point, item.uuid()));
    }
    if let SchItem::Line(line) = item {
        let point = align(reference, current_grid, use_grid);
        let possible = if line.start.x == line.end.x {
            Some(V2::new(line.start.x, point.y))
        } else if line.start.y == line.end.y {
            Some(V2::new(point.x, line.start.y))
        } else {
            None
        };
        if let Some(possible) = possible.filter(|&possible| test_segment_hit(possible, line.start, line.end, 0)) {
            anchors.push((possible, line.uuid));
        }
    }
}

fn grid_snap(engine: &Engine, args: &Args) -> Result<Value, CommandError> {
    let design = engine.design();
    let (doc, inferred) = schematic_document_arg(design, args)?;
    let origin = point_iu("at", args.point("at"))?;
    let skip = args.opt_ids("skip").unwrap_or_default();
    let work = Work::new(design, doc);
    let mut kind = match args.text("grid") {
        "wires" => Grid::Wires,
        "text" => Grid::Text,
        "graphics" => Grid::Graphics,
        _ => Grid::Connectable,
    };
    let sizes = GridSizes::of(args);
    let skipped: Vec<Grid> = skip.iter().filter_map(|&id| work.get(id)).map(|item| item_grid(&work, &item)).collect();
    if let Some(&widest) = skipped.iter().max_by_key(|&&grid| sizes.of_kind(grid)) {
        kind = widest;
    }
    let use_grid = args.bool("snap_to_grid");
    let snap_range = mils_to_iu(SNAP_RANGE);
    let snap_distance = f64::from(V2::new(snap_range, snap_range).euclidean_norm());
    let area = Box2I::new(V2::new(origin.x - snap_range / 2, origin.y - snap_range / 2), V2L::new(i64::from(snap_range), i64::from(snap_range)));
    let screen = design.screen(doc);
    let mut anchors = Vec::new();
    for item in screen.items.iter().filter(|item| !skip.contains(&item.uuid())) {
        if work.bbox(item).intersects(&area) {
            compute_anchors(item, &work, &screen.lib_symbols, origin, use_grid, sizes.current, &mut anchors);
        }
    }
    let mut nearest: Option<(f64, V2, Kiid)> = None;
    if kind != Grid::Graphics {
        for &(point, id) in &anchors {
            let dist = point.distance(origin);
            if nearest.is_none_or(|(best, _, _)| dist < best) {
                nearest = Some((dist, point, id));
            }
        }
    }
    let size = sizes.of_kind(kind);
    let nearest_grid = align(origin, size, use_grid);
    let (point, snapped, item) = match nearest {
        Some((dist, point, id)) if dist < snap_distance => {
            if use_grid && f64::from((nearest_grid - origin).euclidean_norm()) < snap_distance {
                (nearest_grid, "grid", None)
            } else {
                (point, "anchor", Some(id.to_string()))
            }
        }
        _ if use_grid => (nearest_grid, "grid", None),
        _ => (origin, "none", None),
    };
    let mut value = json!({
        "at": [i64::from(point.x) * 100, i64::from(point.y) * 100],
        "grid": i64::from(size) * 100,
        "snapped_to": snapped,
        "item": item,
    });
    if let Some(name) = inferred {
        value["document"] = json!(name);
    }
    Ok(value)
}

#[cfg(test)]
mod tests;
