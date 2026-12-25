// Port of KiCad 10.0.8 eeschema/tools/sch_drag_net_collision.cpp (Initialize, Update as eeschema/tools/sch_move_tool.cpp
// calls it without preview net assignments, analyzeJunction, recordItemNet, recordOriginalConnections,
// collectDisconnectedMarkers) and JUNCTION_HELPERS::PreviewJunctions of eeschema/junction_helpers.cpp.

use crate::core::ReadScope;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::geom::V2;
use crate::geom::box2::Box2I;
use crate::kiid::Kiid;
use crate::sch::bounding_box::junction_radius;
use crate::sch::common::Color;
use crate::sch::connectivity::connection::ConnectionType;
use crate::sch::connectivity::graph::ConnectionGraph;
use crate::sch::connectivity::items::{ItemType, is_point_on_segment};
use crate::sch::items::Junction;
use crate::sch::screen::SchItem;
use crate::sch::wires;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::design::Design;
use super::super::queries::QueryDef;
use super::super::{CommandError, Engine};
use super::frame::{self, DragMarkers};
use super::{Drag, Kind, Node};

const MIN_MARKER_RADIUS: f64 = 800.0;
const SCHEMATIC_NM: f64 = 100.0;

pub(in crate::core) const DRAG_NET_COLLISION: QueryDef = QueryDef {
    name: "schematic.drag_net_collision",
    effects: &[],
    scope: ReadScope::Schematic,
    title: "Net collisions of a drag",
    description: "Returns the markers that KiCad's drag shows while items are dragged by an offset in nanometres: a \
                  collision circle at each junction where the dragged items would join items of other nets, and a \
                  disconnection pair of circles with a line where a connection of the selected items would open. The net \
                  of an item is the one that it had before the drag. Positions and radii are in nanometres.",
    args: &[
        ArgDef::new("ids", ArgKind::Ids, "The items to drag.").required(),
        ArgDef::new("dx", ArgKind::Integer, "The offset to the right, in nanometres.").default("0"),
        ArgDef::new("dy", ArgKind::Integer, "The offset down, in nanometres.").default("0"),
        ArgDef::new("page", ArgKind::Text, "Page number or sheet path (/uuid/uuid) of the sheet, when several sheets use the document's file. Omitted: the first sheet path."),
    ],
    run: drag_net_collision,
};

struct OriginalConnection {
    item_a: Node,
    index_a: usize,
    item_b: Node,
    index_b: usize,
}

pub(super) struct Monitor {
    nets: BTreeMap<Node, i32>,
    original_connections: Vec<OriginalConnection>,
}

fn drag_net_collision(engine: &Engine, args: &Args) -> Result<Value, CommandError> {
    let design = engine.design();
    let session = frame::session(design, engine.revision(), args.ids("ids"), &[], args.opt_text("page"))?;
    let delta = design.offset(session.doc, args.int("dx"), args.int("dy"))?;
    let markers = frame::moved(design, &session, delta).1.markers;
    let at = |point: V2| json!([i64::from(point.x) * SCHEMATIC_NM as i64, i64::from(point.y) * SCHEMATIC_NM as i64]);
    Ok(json!({
        "collisions": markers.collisions.iter().map(|&(point, radius)| json!({ "at": at(point), "radius": radius * SCHEMATIC_NM })).collect::<Vec<_>>(),
        "disconnections": markers
            .disconnections
            .iter()
            .map(|&(a, b, radius)| json!({ "a": at(a), "b": at(b), "radius": radius * SCHEMATIC_NM }))
            .collect::<Vec<_>>(),
    }))
}

fn connectable(drag: &Drag, node: Node) -> bool {
    match node {
        Node::Item(index) => wires::is_connectable(&drag.items[index]),
        Node::Pin(..) => true,
    }
}

fn is_connected_or_on_line(drag: &Drag, node: Node, point: V2) -> bool {
    drag.is_connected(node, point)
        || matches!(node, Node::Item(index) if matches!(&drag.items[index], SchItem::Line(line) if wires::line_hit_test(line, point, 0)))
}

fn pen_width(drag: &Drag, node: Node) -> i32 {
    match node {
        Node::Item(index) => match &drag.items[index] {
            SchItem::Line(line) => wires::line_pen_width(line),
            SchItem::BusEntry(entry) if entry.stroke.width > 0 => entry.stroke.width,
            SchItem::BusEntry(_) => wires::DEFAULT_WIRE_WIDTH,
            _ => 0,
        },
        Node::Pin(..) => 0,
    }
}

fn net_code(graph: &ConnectionGraph, drag: &Drag, screen: usize, sheet: usize, node: Node) -> Option<i32> {
    let first = |index: usize| graph.table.first[screen][index];
    let id = match node {
        Node::Item(index) => match drag.kind(node) {
            Kind::Symbol | Kind::Sheet => return None,
            _ => first(index).filter(|&id| graph.item(id).ty != ItemType::Notes)?,
        },
        Node::Pin(index, pin) => first(index).map(|id| id + pin)?,
    };
    let connection = graph.conns.get(graph.connection(id, sheet)?);
    (connection.kind == ConnectionType::Net && connection.net_code > 0).then_some(connection.net_code)
}

impl Monitor {
    pub(super) fn initialize(drag: &Drag, graph: &ConnectionGraph, screen: usize, sheet: usize) -> Monitor {
        let mut nets = BTreeMap::new();
        for node in (0..drag.items.len()).map(Node::Item).chain(drag.user_selection.iter().copied()) {
            if connectable(drag, node)
                && let Some(code) = net_code(graph, drag, screen, sheet, node)
            {
                nets.insert(node, code);
            }
        }
        Monitor { nets, original_connections: record_original_connections(drag) }
    }

    pub(super) fn markers(&self, drag: &Drag, design: &Design, junctions: &[V2]) -> DragMarkers {
        let diameter = f64::from(2 * junction_radius(&junction_at(V2::ZERO), &design.drawing));
        let radius = (diameter * 1.5).max(MIN_MARKER_RADIUS);
        let collisions = junctions.iter().filter(|&&position| self.junction_collides(drag, position)).map(|&position| (position, radius)).collect();
        DragMarkers { collisions, disconnections: self.disconnections(drag) }
    }

    fn junction_collides(&self, drag: &Drag, position: V2) -> bool {
        let mut all_nets = BTreeSet::new();
        let mut moved_nets = BTreeSet::new();
        let mut moved_original_nets = BTreeSet::new();
        let mut stationary_original_nets = BTreeSet::new();
        let mut accumulate = |node: Node| {
            if !connectable(drag, node) || !is_connected_or_on_line(drag, node, position) {
                return;
            }
            let Some(&net) = self.nets.get(&node) else { return };
            all_nets.insert(net);
            if drag.is_selected(node) {
                moved_nets.insert(net);
                moved_original_nets.insert(net);
            } else {
                stationary_original_nets.insert(net);
            }
        };
        for index in drag.overlapping(&Box2I::from_size(position, V2::ZERO)) {
            accumulate(Node::Item(index));
        }
        for &node in &drag.selection {
            accumulate(node);
        }
        let preview_collision = !moved_nets.is_empty() && all_nets.len() >= 2;
        let original_collision = moved_original_nets.iter().any(|moved| stationary_original_nets.iter().any(|stationary| moved != stationary));
        preview_collision || original_collision
    }

    fn disconnections(&self, drag: &Drag) -> Vec<(V2, V2, f64)> {
        let mut markers = Vec::new();
        for connection in &self.original_connections {
            let (item_a, item_b) = (connection.item_a, connection.item_b);
            if !connectable(drag, item_a) || !connectable(drag, item_b) {
                continue;
            }
            let (points_a, points_b) = (drag.connection_points(item_a), drag.connection_points(item_b));
            let (Some(&point_a), Some(&point_b)) = (points_a.get(connection.index_a), points_b.get(connection.index_b)) else { continue };
            let on_line = |node: Node, point: V2| matches!(node, Node::Item(index) if matches!(&drag.items[index], SchItem::Line(line) if wires::line_hit_test(line, point, 0)));
            if point_a == point_b || on_line(item_b, point_a) || on_line(item_a, point_b) {
                continue;
            }
            if !drag.is_selected(item_a) && !drag.is_selected(item_b) {
                continue;
            }
            let radius = MIN_MARKER_RADIUS.max(f64::from(pen_width(drag, item_a))).max(f64::from(pen_width(drag, item_b)));
            markers.push((point_a, point_b, radius));
        }
        markers
    }
}

pub(super) fn junction_at(position: V2) -> Junction {
    Junction { position, diameter: 0, color: Color::UNSPECIFIED, uuid: Kiid::random() }
}

fn record_original_connections(drag: &Drag) -> Vec<OriginalConnection> {
    let mut recorded: Vec<OriginalConnection> = Vec::new();
    for &item in &drag.user_selection {
        if !connectable(drag, item) {
            continue;
        }
        for (index, &point) in drag.connection_points(item).iter().enumerate() {
            for candidate_index in drag.overlapping(&Box2I::from_size(point, V2::ZERO)) {
                let candidate = Node::Item(candidate_index);
                if candidate == item || !connectable(drag, candidate) || !drag.can_connect(candidate, item) || !is_connected_or_on_line(drag, candidate, point) {
                    continue;
                }
                let Some(candidate_point_index) = drag.connection_points(candidate).iter().position(|&candidate_point| candidate_point == point) else { continue };
                let ((first, first_index), (second, second_index)) =
                    if candidate < item { ((candidate, candidate_point_index), (item, index)) } else { ((item, index), (candidate, candidate_point_index)) };
                if !drag.is_selected(first) && !drag.is_selected(second) {
                    continue;
                }
                let known = recorded.iter().any(|c| c.item_a == first && c.index_a == first_index && c.item_b == second && c.index_b == second_index);
                if !known {
                    recorded.push(OriginalConnection { item_a: first, index_a: first_index, item_b: second, index_b: second_index });
                }
            }
        }
    }
    recorded
}

pub(super) fn preview_junctions(drag: &Drag) -> Vec<V2> {
    let live: Vec<SchItem> = (0..drag.items.len()).filter(|&index| !drag.removed[index]).map(|index| drag.items[index].clone()).collect();
    let connections = wires::connections(&live, drag.lib_symbols);
    let dragged_lines = drag.new_drag_lines.iter().chain(&drag.changed_drag_lines).map(|&index| Node::Item(index));
    let mut points = Vec::new();
    for node in drag.selection.iter().copied().chain(dragged_lines) {
        if matches!(node, Node::Item(index) if drag.removed[index]) || !connectable(drag, node) {
            continue;
        }
        points.extend(drag.connection_points(node));
        if let Node::Item(index) = node
            && let SchItem::Line(line) = &drag.items[index]
        {
            points.extend(connections.iter().copied().filter(|&point| is_point_on_segment(line.start, line.end, point)));
        }
    }
    points.sort_by(|a, b| a.x.cmp(&b.x).then(a.y.cmp(&b.y)));
    points.dedup();
    points.retain(|&point| wires::analyze_point(&live, drag.lib_symbols, point, false).allows_explicit_junction());
    points
}
