// Port of KiCad 10.0.8 eeschema/sch_item_alignment.cpp (AlignSchematicItemsToGrid) and SCH_MOVE_TOOL::AlignToGrid
// (eeschema/tools/sch_move_tool.cpp), with EE_GRID_HELPER::GetSelectionGrid (eeschema/tools/ee_grid_helper.cpp).

use std::collections::{BTreeMap, BTreeSet};

use crate::geom::V2;
use crate::sch::screen::SchItem;

use super::super::args::{ArgDef, ArgKind, Args};
use super::super::commands::CommandDef;
use super::super::commit::Commit;
use super::super::sch_edit;
use super::super::sch_grid::{self, Grid, GridSizes};
use super::super::CommandError;
use super::{Drag, ENDPOINT, Kind, Mode, Node, SELECTED, STARTPOINT};

pub(in super::super) const ITEM_ALIGN_TO_GRID: CommandDef = CommandDef {
    name: "item.align_to_grid",
    effects: &[],
    title: "Align items to grid",
    description: "Moves schematic items onto the grid of the selection (the largest grid of its items: 50 mils for \
                  connectable items, wires and graphics, 10 mils for texts) as KiCad's Align Items to Grid does: each \
                  end of a wire moves to its nearest grid point and drags what is connected there, a text moves its \
                  position, a sheet snaps its corners and its pins, and any other item moves by the grid offset that \
                  most of its connection points share, dragging its wires. Items without connection points stay. Then \
                  the cleanup of a move.",
    args: &[
        ArgDef::new("ids", ArgKind::Ids, "The items to align; also sheet pins, which slide along their sheet's edge.").required(),
        ArgDef::new("grid_current", ArgKind::Length, "The size of the current grid in nanometres; by default 50 mils."),
        ArgDef::new("grid_connectable", ArgKind::Length, "The size of the grid of connectable items in nanometres; by default 50 mils."),
        ArgDef::new("grid_wires", ArgKind::Length, "The size of the grid of wires in nanometres; by default 50 mils."),
        ArgDef::new("grid_text", ArgKind::Length, "The size of the grid of text in nanometres; by default 10 mils."),
        ArgDef::new("grid_graphics", ArgKind::Length, "The size of the grid of graphics in nanometres; by default the current grid."),
    ],
    kicad_actions: &["eeschema.AlignToGrid"],
    run: item_align_to_grid,
};

fn item_align_to_grid(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let (doc, targets) = sch_edit::selection(commit, args.ids("ids"))?;
    let mut drag = Drag::new(commit.design(), doc, &targets, Mode::Drag);
    let sizes = GridSizes::of(args);
    let grid = sizes.of_kind(drag.selection_grid(&sizes));
    drag.store_sheet_pin_positions();
    drag.record_redundant_junctions();
    drag.align_items_to_grid(grid);
    let mut result = drag.result(doc);
    result.trim_dangling = false;
    result.apply(commit, doc)
}

impl Drag<'_> {
    fn selection_grid(&self, sizes: &GridSizes) -> Grid {
        let grid_of = |node: Node| match node {
            Node::Item(index) => sch_grid::item_grid(&self.work, &self.items[index]),
            Node::Pin(..) => Grid::Connectable,
        };
        let mut grid = grid_of(self.user_selection[0]);
        for &node in &self.user_selection {
            let item_grid = grid_of(node);
            if sizes.of_kind(item_grid) > sizes.of_kind(grid) {
                grid = item_grid;
            }
        }
        grid
    }

    fn store_sheet_pin_positions(&mut self) {
        for index in 0..self.items.len() {
            if self.kind(Node::Item(index)) != Kind::Sheet {
                continue;
            }
            for pin in 0..self.sheet(index).pins.len() {
                let node = Node::Pin(index, pin);
                self.stored_pos.insert(node, self.position(node));
            }
        }
    }

    fn parent_selected(&self, node: Node) -> bool {
        matches!(node, Node::Pin(sheet, _) if self.is_selected(Node::Item(sheet)))
    }

    fn align_items_to_grid(&mut self, grid: i32) {
        let align = |point: V2| sch_grid::align(point, grid, true);
        let original_wire_ends: BTreeMap<usize, (V2, V2)> = (0..self.items.len())
            .filter(|&index| self.is_line(Node::Item(index)))
            .map(|index| (index, (self.line(index).start, self.line(index).end)))
            .collect();
        let items = self.user_selection.clone();
        let mut selected_sheet_pin_positions = BTreeSet::new();
        for &node in &items {
            if let Node::Item(index) = node
                && self.kind(node) == Kind::Sheet
            {
                selected_sheet_pin_positions.extend(self.sheet(index).pins.iter().map(|pin| pin.text.pos));
            }
        }
        let mut pin_pos_to_wires: BTreeMap<V2, Vec<(usize, u32)>> = BTreeMap::new();
        for &node in &items {
            let Node::Item(index) = node else { continue };
            if !self.is_line(node) {
                continue;
            }
            let (start, end) = (self.line(index).start, self.line(index).end);
            if selected_sheet_pin_positions.contains(&start) {
                pin_pos_to_wires.entry(start).or_default().push((index, STARTPOINT));
            }
            if selected_sheet_pin_positions.contains(&end) {
                pin_pos_to_wires.entry(end).or_default().push((index, ENDPOINT));
            }
        }
        for node in items {
            match (node, self.kind(node)) {
                (Node::Item(index), Kind::Wire | Kind::Bus | Kind::Notes) => {
                    let (start, end) = (self.line(index).start, self.line(index).end);
                    for (flag, point) in [(STARTPOINT, start), (ENDPOINT, end)] {
                        let mut drag_items = vec![node];
                        self.flags.insert(node, SELECTED | flag);
                        self.get_connected_drag_items(node, point, &mut drag_items);
                        let unique_items: BTreeSet<Node> = drag_items.into_iter().collect();
                        let delta = align(point) - point;
                        if delta != V2::ZERO {
                            for drag_item in unique_items {
                                if !self.parent_selected(drag_item) {
                                    self.move_item(drag_item, delta);
                                }
                            }
                        }
                    }
                }
                (Node::Item(index), _) if matches!(self.items[index], SchItem::Text(_)) => {
                    let position = self.position(node);
                    let delta = align(position) - position;
                    if delta != V2::ZERO {
                        self.move_item(node, delta);
                    }
                }
                (Node::Item(index), Kind::Sheet) => {
                    self.align_sheet(index, &align, &original_wire_ends, &selected_sheet_pin_positions, &pin_pos_to_wires);
                }
                _ => self.align_by_connections(node, &align),
            }
        }
    }

    fn align_sheet(
        &mut self,
        index: usize,
        align: &dyn Fn(V2) -> V2,
        original_wire_ends: &BTreeMap<usize, (V2, V2)>,
        selected_sheet_pin_positions: &BTreeSet<V2>,
        pin_pos_to_wires: &BTreeMap<V2, Vec<(usize, u32)>>,
    ) {
        let top_left = self.sheet(index).position;
        let bottom_right = top_left + self.sheet(index).size;
        let tl_delta = align(top_left) - top_left;
        let br_delta = align(bottom_right) - bottom_right;
        let pin_count = self.sheet(index).pins.len();
        let mut original_pin_positions = Vec::with_capacity(pin_count);
        let mut pin_drag_items = Vec::with_capacity(pin_count);
        for pin in 0..pin_count {
            let node = Node::Pin(index, pin);
            let position = self.position(node);
            let mut list = Vec::new();
            self.get_connected_drag_items(node, position, &mut list);
            original_pin_positions.push(position);
            pin_drag_items.push(list);
        }
        if tl_delta != V2::ZERO || br_delta != V2::ZERO {
            self.move_item(Node::Item(index), tl_delta);
            let SchItem::Sheet(sheet) = &mut self.items[index] else { unreachable!("the node is a sheet") };
            sheet.size = sheet.size - tl_delta + br_delta;
        }
        for pin in 0..pin_count {
            let node = Node::Pin(index, pin);
            self.stored_pos.insert(node, self.position(node));
        }
        for pin in 0..pin_count {
            let node = Node::Pin(index, pin);
            let original = original_pin_positions[pin];
            let pin_pos = self.position(node);
            let target = match pin_pos_to_wires.get(&original).and_then(|wires| wires.first()) {
                Some(&(wire, flag)) => {
                    if flag == STARTPOINT {
                        self.line(wire).start
                    } else {
                        self.line(wire).end
                    }
                }
                None => {
                    let can_drag_wires = pin_drag_items[pin].iter().all(|&drag_item| {
                        let Node::Item(wire) = drag_item else { return true };
                        let Some(&(start, end)) = original_wire_ends.get(&wire) else { return true };
                        let other_end = if start == original { end } else { start };
                        selected_sheet_pin_positions.contains(&other_end)
                    });
                    if can_drag_wires { align(pin_pos) } else { V2::new(pin_pos.x, original.y) }
                }
            };
            let delta = target - pin_pos;
            let total_delta = target - original;
            if delta != V2::ZERO {
                self.move_item(node, delta);
            }
            for &drag_item in &pin_drag_items[pin] {
                if !self.parent_selected(drag_item) && total_delta != V2::ZERO {
                    self.move_item(drag_item, total_delta);
                }
            }
        }
    }

    fn align_by_connections(&mut self, node: Node, align: &dyn Fn(V2) -> V2) {
        let connections = self.connection_points(node);
        let mut drag_items = Vec::new();
        for &point in &connections {
            self.get_connected_drag_items(node, point, &mut drag_items);
        }
        let mut shifts: BTreeMap<V2, u32> = BTreeMap::new();
        let mut most_common = V2::ZERO;
        let mut max_count = 0;
        for &connection in &connections {
            let shift = align(connection) - connection;
            let count = shifts.entry(shift).or_insert(0);
            *count += 1;
            if *count > max_count {
                most_common = shift;
                max_count = *count;
            }
        }
        if most_common != V2::ZERO {
            self.move_item(node, most_common);
            for drag_item in drag_items {
                if !self.parent_selected(drag_item) {
                    self.move_item(drag_item, most_common);
                }
            }
        }
    }
}
