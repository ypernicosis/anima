// Port of KiCad 10.0.8 eeschema/tools/sch_move_tool.cpp (performItemMove for the first cursor motion, orthoLineDrag,
// moveItem in DRAG mode, spreadMovingSheetPinGroups, sheetBorderPos), MoveSchematicItem of
// eeschema/sch_item_alignment.cpp, and SELECTION::GetItemsSortedByTypeAndXY of common/tool/selection.cpp.

use crate::geom::V2;
use crate::geom::eda_angle::EdaAngle;
use crate::geom::seg::Seg;
use crate::geom::util::sign;
use crate::kiid::Kiid;
use crate::sch::screen::SchItem;
use crate::sch::sheet::{Sheet, SheetSide};
use crate::sch::wires;

use super::super::{sch_edit, sch_item};
use super::{Drag, ENDPOINT, IS_NEW, Kind, Mode, Node, SELECTED_BY_DRAG, STARTPOINT, line_angle, mid_point, new_line, sheet_border_arc};

const SHEET_PIN_RANK: u8 = 21;

fn sheet_border_pos(sheet: &Sheet, arc: i64) -> (V2, SheetSide) {
    let (left, top) = (i64::from(sheet.position.x), i64::from(sheet.position.y));
    let (w, h) = (i64::from(sheet.size.x), i64::from(sheet.size.y));
    let (right, bottom) = (left + w, top + h);
    let perimeter = 2 * (w + h);
    let point = |x: i64, y: i64| V2::new(x as i32, y as i32);
    if perimeter <= 0 {
        return (point(left, top), SheetSide::Top);
    }
    let arc = arc.rem_euclid(perimeter);
    if arc <= w {
        (point(left + arc, top), SheetSide::Top)
    } else if arc <= w + h {
        (point(right, top + (arc - w)), SheetSide::Right)
    } else if arc <= 2 * w + h {
        (point(right - (arc - w - h), bottom), SheetSide::Bottom)
    } else {
        (point(left, bottom - (arc - 2 * w - h)), SheetSide::Left)
    }
}

impl Drag<'_> {
    pub(super) fn perform_item_move(&mut self, delta: V2) {
        let (mut x_bends, mut y_bends) = (1, 1);
        for split in [V2::new(delta.x, 0), V2::new(0, delta.y)] {
            if split == V2::ZERO {
                continue;
            }
            for node in self.sorted_selection(delta.x >= 0, delta.y >= 0) {
                if let Node::Pin(sheet, _) = node
                    && self.is_selected(Node::Item(sheet))
                {
                    continue;
                }
                if let Node::Item(line) = node
                    && self.mode == Mode::Drag
                    && self.is_line(node)
                    && self.has(node, STARTPOINT) != self.has(node, ENDPOINT)
                    && !self.has(node, SELECTED_BY_DRAG | IS_NEW)
                {
                    self.ortho_line_drag(line, split, &mut x_bends, &mut y_bends);
                }
                self.move_item(node, split);
                self.pull_lines_to_sheet_pins();
            }
            self.follow_special_case_labels(split);
        }
        self.spread_moving_sheet_pin_groups();
    }

    fn sort_key(&self, node: Node) -> (u8, V2, Kiid) {
        match node {
            Node::Item(index) => {
                let item = &self.items[index];
                let position = match item {
                    SchItem::Line(line) => mid_point(line),
                    item => sch_item::position(item).unwrap_or(V2::ZERO),
                };
                (item.type_rank(), position, item.uuid())
            }
            Node::Pin(sheet, pin) => {
                let pin = &self.sheet(sheet).pins[pin];
                (SHEET_PIN_RANK, pin.text.pos, pin.uuid)
            }
        }
    }

    fn sorted_selection(&self, left_before_right: bool, top_before_bottom: bool) -> Vec<Node> {
        let mut sorted = self.selection.clone();
        sorted.sort_by(|&a, &b| {
            let ((a_rank, a_pos, a_id), (b_rank, b_pos, b_id)) = (self.sort_key(a), self.sort_key(b));
            let directed = |a: i32, b: i32, forward: bool| if forward { a.cmp(&b) } else { b.cmp(&a) };
            a_rank.cmp(&b_rank).then_with(|| match (a_pos.x == b_pos.x, a_pos.y == b_pos.y) {
                (true, true) => a_id.cmp(&b_id),
                (true, false) => directed(a_pos.y, b_pos.y, top_before_bottom),
                (false, _) => directed(a_pos.x, b_pos.x, left_before_right),
            })
        });
        sorted
    }

    pub(super) fn move_item(&mut self, node: Node, delta: V2) {
        match node {
            Node::Item(index) => match self.kind(node) {
                Kind::Wire | Kind::Bus | Kind::Notes => {
                    let flags = self.flags_of(node);
                    let line = self.line_mut(index);
                    if flags & STARTPOINT != 0 {
                        line.start += delta;
                    }
                    if flags & ENDPOINT != 0 {
                        line.end += delta;
                    }
                }
                Kind::Label if self.special_case_labels.contains_key(&index) => {}
                _ => sch_item::move_item(&mut self.items[index], delta),
            },
            Node::Pin(sheet, pin) => {
                let stored = self.stored_pos[&node] + delta;
                self.stored_pos.insert(node, stored);
                let sheet_item = self.sheet(sheet).clone();
                let mut moved = sheet_item.pins[pin].clone();
                sheet_item.constrain_on_edge(&mut moved, stored);
                self.set_sheet_pin(sheet, pin, moved);
            }
        }
    }

    fn set_sheet_pin(&mut self, sheet: usize, pin: usize, value: crate::sch::sheet::SheetPin) {
        if let SchItem::Sheet(found) = &mut self.items[sheet] {
            found.pins[pin] = value;
        }
    }

    fn set_label_position(&mut self, label: usize, position: V2) {
        let delta = position - self.position(Node::Item(label));
        sch_item::move_item(&mut self.items[label], delta);
    }

    fn pull_lines_to_sheet_pins(&mut self) {
        let pins: Vec<(Node, usize, bool)> = self.special_case_sheet_pins.iter().map(|(&pin, &(line, at_start))| (pin, line, at_start)).collect();
        for (pin, line, at_start) in pins {
            let position = self.position(pin);
            let flags = self.flags_of(Node::Item(line));
            let line = self.line_mut(line);
            if at_start && flags & STARTPOINT != 0 {
                line.start = position;
            } else if !at_start && flags & ENDPOINT != 0 {
                line.end = position;
            }
        }
    }

    fn follow_special_case_labels(&mut self, split: V2) {
        let labels: Vec<usize> = self.special_case_labels.keys().copied().collect();
        for label in labels {
            let info = &self.special_case_labels[&label];
            let attached = info.attached_line;
            let line = self.line(attached).clone();
            if info.track_moving_end {
                sch_item::move_item(&mut self.items[label], split);
                let original = info.original_label_pos;
                if line.start != line.end && wires::line_hit_test(&line, original, 1) && original != line.start && original != line.end {
                    self.set_label_position(label, original);
                    let info = self.special_case_labels.get_mut(&label).expect("the label is a special case");
                    info.track_moving_end = false;
                    info.original_line_start = line.start;
                    info.original_line_end = line.end;
                }
                continue;
            }
            let delta_start = line.start - info.original_line_start;
            let delta_end = line.end - info.original_line_end;
            let original = info.original_label_pos;
            if delta_start == delta_end {
                self.set_label_position(label, original + delta_start);
                continue;
            }
            let start_drags = self.has(Node::Item(attached), STARTPOINT);
            self.set_label_position(label, original + if start_drags { delta_end } else { delta_start });
            let position = self.position(Node::Item(label));
            if !wires::line_hit_test(&line, position, 1) {
                let nearest = Seg::new(line.start, line.end).nearest_point(position);
                self.set_label_position(label, nearest);
                if nearest == if start_drags { line.start } else { line.end } {
                    self.special_case_labels.get_mut(&label).expect("the label is a special case").track_moving_end = true;
                }
            }
        }
    }

    fn stored_line_angle(&self, line: usize) -> EdaAngle {
        self.stored_angle.get(&line).copied().unwrap_or(EdaAngle::degrees(0.0))
    }

    fn ortho_line_drag(&mut self, line: usize, split: V2, x_bends: &mut i32, y_bends: &mut i32) {
        let split_angle = EdaAngle::from_vector(split);
        let current = self.line(line).clone();
        let zero_length = current.start == current.end;
        if split_angle.is_parallel_to(line_angle(&current)) && !zero_length {
            return;
        }
        let start_drags = self.has(Node::Item(line), STARTPOINT);
        let (selected_end, unselected_end) = if start_drags { (current.start, current.end) } else { (current.end, current.start) };
        let cache = self.line_connection_cache.entry(line).or_default().clone();
        let found_attachment = !cache.is_empty();
        let found_junction = cache.iter().any(|&node| self.kind(node) == Kind::Junction);
        let mut found_line = None;
        for &node in &cache {
            let Node::Item(index) = node else { continue };
            if !self.is_line(node) {
                continue;
            }
            let connected = self.line(index);
            let connected_zero = connected.start == connected.end;
            if split_angle.is_parallel_to(line_angle(connected)) && !connected_zero {
                found_line = Some(index);
            }
            if found_line.is_none() && connected_zero {
                found_line = Some(index);
            }
        }
        let prefer_original_line = found_line.is_some_and(|found| {
            let found = self.line(found);
            found.start == found.end && zero_length && split_angle.is_parallel_to(self.stored_line_angle(line))
        });
        if !prefer_original_line && found_line.is_none() && found_junction {
            let added = self.push_item(SchItem::Line(new_line(current.layer, unselected_end, unselected_end)), IS_NEW);
            self.new_drag_lines.push(added);
            let attachments = self.line_connection_cache.insert(line, vec![Node::Item(added)]).unwrap_or_default();
            self.line_connection_cache.insert(added, attachments);
            found_line = Some(added);
        }
        match found_line {
            Some(found) if !prefer_original_line => self.drag_found_line(line, found, split, start_drags, unselected_end),
            _ if zero_length => {}
            _ if found_attachment && line_angle(&current).is_cardinal() => {
                self.add_bend(line, &current, split, (selected_end, unselected_end), (x_bends, y_bends));
            }
            _ if !found_attachment => {
                let line = self.line_mut(line);
                if start_drags {
                    line.end += split;
                } else {
                    line.start += split;
                }
            }
            _ => {}
        }
    }

    fn drag_found_line(&mut self, line: usize, found: usize, split: V2, start_drags: bool, unselected_end: V2) {
        let found_node = Node::Item(found);
        if !self.has(found_node, IS_NEW) && !self.is_selected(found_node) && !self.changed_drag_lines.contains(&found) {
            self.changed_drag_lines.push(found);
        }
        let moved = self.line_mut(found);
        if moved.start == unselected_end {
            moved.start += split;
        } else if moved.end == unselected_end {
            moved.end += split;
        }
        let bend_line = match self.line_connection_cache.get(&found).and_then(|list| list.first()) {
            Some(&Node::Item(index)) if self.is_line(Node::Item(index)) => Some(index),
            _ => None,
        };
        let found_zero = self.line(found).start == self.line(found).end;
        match bend_line {
            Some(bend) if self.has(found_node, IS_NEW) && found_zero && self.has(Node::Item(bend), IS_NEW) => {
                let bend_end = self.line(bend).end;
                let dragged = self.line_mut(line);
                if start_drags {
                    dragged.end = bend_end;
                } else {
                    dragged.start = bend_end;
                }
                let (start, end) = (dragged.start, dragged.end);
                for info in self.special_case_labels.values_mut() {
                    if info.attached_line == bend || info.attached_line == found {
                        info.attached_line = line;
                        info.original_line_start = start;
                        info.original_line_end = end;
                    }
                }
                let attachments = self.line_connection_cache.insert(bend, Vec::new()).unwrap_or_default();
                self.line_connection_cache.insert(line, attachments);
                self.line_connection_cache.insert(found, Vec::new());
                self.removed[bend] = true;
                self.removed[found] = true;
                self.new_drag_lines.retain(|&added| added != bend && added != found);
            }
            _ => {
                let dragged = self.line_mut(line);
                if start_drags {
                    dragged.end += split;
                } else {
                    dragged.start += split;
                }
            }
        }
    }

    fn add_bend(&mut self, line: usize, current: &crate::sch::items::Line, split: V2, ends: (V2, V2), bends: (&mut i32, &mut i32)) {
        let (selected_end, unselected_end) = ends;
        let (x_bends, y_bends) = bends;
        let grid = f64::from(sch_edit::grid());
        let x_length = (unselected_end.x - selected_end.x).abs();
        let y_length = (unselected_end.y - selected_end.y).abs();
        let x_move = ((f64::from(x_length) - f64::from(*x_bends) * grid) * f64::from(sign(selected_end.x - unselected_end.x))) as i32;
        let y_move = ((f64::from(y_length) - f64::from(*y_bends) * grid) * f64::from(sign(selected_end.y - unselected_end.y))) as i32;
        let mut first = new_line(current.layer, unselected_end, unselected_end);
        first.start += V2::new(x_move, y_move);
        let first_start = first.start;
        let a = self.push_item(SchItem::Line(first), IS_NEW);
        self.new_drag_lines.push(a);
        let mut second = new_line(current.layer, first_start, first_start);
        second.start += split;
        let b = self.push_item(SchItem::Line(second), IS_NEW | STARTPOINT);
        self.new_drag_lines.push(b);
        *x_bends += i32::from(split.y != 0);
        *y_bends += i32::from(split.x != 0);
        let offset = V2::new(if split.x != 0 { split.x } else { x_move }, if split.y != 0 { split.y } else { y_move });
        let start_drags = self.has(Node::Item(line), STARTPOINT);
        let dragged = self.line_mut(line);
        if start_drags {
            dragged.end += offset;
        } else {
            dragged.start += offset;
        }
        let attachments = self.line_connection_cache.get(&line).cloned().unwrap_or_default();
        let (a_start, a_end) = (self.line(a).start, self.line(a).end);
        for &node in &attachments {
            let Node::Item(label) = node else { continue };
            let at_selected_end = self.position(node) == selected_end;
            let Some(info) = self.special_case_labels.get_mut(&label) else { continue };
            if at_selected_end {
                info.track_moving_end = true;
            } else {
                info.attached_line = a;
                info.original_line_start = a_start;
                info.original_line_end = a_end;
            }
        }
        self.line_connection_cache.insert(a, attachments);
        self.line_connection_cache.entry(b).or_default().push(Node::Item(a));
        self.line_connection_cache.insert(line, vec![Node::Item(b)]);
    }

    fn spread_moving_sheet_pin_groups(&mut self) {
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for &node in &self.selection {
            let Node::Pin(sheet, pin) = node else { continue };
            if self.is_selected(Node::Item(sheet)) || !self.pin_drag_arc.contains_key(&node) {
                continue;
            }
            match groups.iter_mut().find(|(found, _)| *found == sheet) {
                Some((_, pins)) => pins.push(pin),
                None => groups.push((sheet, vec![pin])),
            }
        }
        for (sheet, pins) in groups {
            if pins.len() < 2 {
                continue;
            }
            let sheet_item = self.sheet(sheet).clone();
            let arc = |pin: usize| self.pin_drag_arc[&Node::Pin(sheet, pin)];
            let start_side = |pin: usize| sheet_border_pos(&sheet_item, arc(pin)).1;
            let reference_side = start_side(pins[0]);
            if pins.iter().any(|&pin| start_side(pin) != reference_side) {
                continue;
            }
            let reference = &sheet_item.pins[pins[0]];
            let slide = sheet_border_arc(&sheet_item, reference.side, reference.text.pos) - arc(pins[0]);
            let targets: Vec<(usize, V2, SheetSide)> = pins
                .iter()
                .map(|&pin| {
                    let (position, side) = sheet_border_pos(&sheet_item, arc(pin) + slide);
                    (pin, position, side)
                })
                .collect();
            for (pin, position, side) in targets {
                let mut moved = sheet_item.pins[pin].clone();
                sheet_item.set_side(&mut moved, side);
                match side {
                    SheetSide::Left | SheetSide::Right => moved.text.pos.y = position.y,
                    SheetSide::Top | SheetSide::Bottom => moved.text.pos.x = position.x,
                }
                self.set_sheet_pin(sheet, pin, moved);
            }
        }
        self.pull_lines_to_sheet_pins();
    }
}
