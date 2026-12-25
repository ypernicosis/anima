// Port of KiCad 10.0.8 eeschema/tools/sch_move_tool.cpp (the motion of doMoveSelection: performItemMove, the
// junctions of JUNCTION_HELPERS::PreviewJunctions and SCH_DRAG_NET_COLLISION_MONITOR::Update; the cleanup of the
// schematic runs only when the move ends).

use std::collections::HashSet;

use crate::geom::V2;
use crate::geom::box2::Box2I;
use crate::kiid::Kiid;
use crate::sch::connectivity::design::Design as Resolver;
use crate::sch::connectivity::items::test_segment_hit;
use crate::sch::items::LineLayer;
use crate::sch::screen::SchItem;

use super::super::design::{Design, DocId};
use super::super::sch_edit::{self, Target};
use super::super::{CommandError, Engine, sch_connection};
use super::net_collision::{self, Monitor};
use super::{Drag, Mode, Node};

pub struct DragSession {
    revision: u64,
    pub(super) doc: DocId,
    targets: Vec<Target>,
    end_only: Vec<Kiid>,
    monitor: Monitor,
    boxes: Vec<Box2I>,
}

#[derive(Debug, Default, PartialEq)]
pub struct DragMarkers {
    pub collisions: Vec<(V2, f64)>,
    pub disconnections: Vec<(V2, V2, f64)>,
}

#[derive(Debug, Default)]
pub struct DragFrame {
    pub changed: HashSet<Kiid>,
    pub removed: HashSet<Kiid>,
    pub bus_junctions: HashSet<Kiid>,
    pub markers: DragMarkers,
}

pub(super) fn session(design: &Design, revision: u64, ids: &[Kiid], end_only: &[Kiid], page: Option<&str>) -> Result<DragSession, CommandError> {
    let (doc, targets) = sch_edit::selection_in(design, ids)?;
    let DocId::Screen(screen) = doc else { unreachable!("a selection is on a screen") };
    let sheet = sch_connection::sheet_of(design, screen, page)?;
    let resolver = Resolver::new(design.schematic(), Vec::new(), design.text_vars.clone());
    let graph = sch_connection::recalculate(design, &resolver);
    let drag = Drag::new(design, doc, &targets, Mode::Drag);
    let monitor = Monitor::initialize(&drag, &graph, screen, sheet);
    let boxes = (0..drag.items.len()).map(|index| drag.bbox(Node::Item(index))).collect();
    Ok(DragSession { revision, doc, targets, end_only: end_only.to_vec(), monitor, boxes })
}

pub(super) fn moved<'a>(design: &'a Design, session: &'a DragSession, delta: V2) -> (Vec<SchItem>, DragFrame) {
    let mut drag = Drag::new(design, session.doc, &session.targets, Mode::Drag);
    drag.unmoved = Some((&design.screen(session.doc).items, &session.boxes));
    drag.select_only_end_points(&session.end_only);
    drag.prepare(delta);
    let junctions = net_collision::preview_junctions(&drag);
    let markers = session.monitor.markers(&drag, design, &junctions);
    let before = &design.screen(session.doc).items;
    let hidden: HashSet<usize> = drag.hidden_junctions.iter().map(|hidden| hidden.junction).collect();
    let mut frame = DragFrame { markers, ..DragFrame::default() };
    let mut items = Vec::with_capacity(drag.items.len() + junctions.len());
    for (index, item) in std::mem::take(&mut drag.items).into_iter().enumerate() {
        if drag.removed[index] || hidden.contains(&index) {
            frame.removed.insert(item.uuid());
            continue;
        }
        if before.get(index) != Some(&item) {
            frame.changed.insert(item.uuid());
        }
        items.push(item);
    }
    for position in junctions {
        let junction = net_collision::junction_at(position);
        let on_bus = items.iter().any(|item| matches!(item, SchItem::Line(line) if line.layer == LineLayer::Bus && test_segment_hit(position, line.start, line.end, 0)));
        if on_bus {
            frame.bus_junctions.insert(junction.uuid);
        }
        frame.changed.insert(junction.uuid);
        items.push(SchItem::Junction(junction));
    }
    (items, frame)
}

impl Engine {
    pub fn drag_session(&self, ids: &[Kiid], end_only: &[Kiid], page: Option<&str>) -> Result<DragSession, CommandError> {
        session(self.design(), self.revision(), ids, end_only, page)
    }

    pub fn drag_frame<R>(&mut self, session: &DragSession, dx: i64, dy: i64, look: impl FnOnce(&Design, &DragFrame) -> R) -> Result<(DragFrame, R), CommandError> {
        if session.revision != self.revision() {
            return Err(CommandError::Refused("the schematic changed since the drag began".to_string()));
        }
        let delta = self.design.offset(session.doc, dx, dy)?;
        let (mut items, frame) = moved(&self.design, session, delta);
        std::mem::swap(&mut self.design.screen_mut(session.doc).items, &mut items);
        let seen = look(&self.design, &frame);
        std::mem::swap(&mut self.design.screen_mut(session.doc).items, &mut items);
        Ok((frame, seen))
    }
}
