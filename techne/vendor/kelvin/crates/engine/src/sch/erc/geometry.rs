// Port of KiCad 10.0.8 eeschema/erc/erc.cpp (TestOffGridEndpoints).

use crate::geom::V2;
use crate::sch::items::LineLayer;
use crate::sch::lib_symbol::PinType;
use crate::sch::screen::SchItem;

use super::Erc;
use super::item::{ErcCode, ErcItem, ItemRef, Part};

impl Erc<'_, '_> {
    fn current_sheet_unit(&self, screen: usize, index: usize) -> i32 {
        let design = self.netlist.design;
        let symbol = design.symbol(screen, index);
        let current = (0..design.sheets.len()).find(|&s| design.sheets[s].path.0.len() == 1 && design.sheets[s].top == 0).unwrap_or(0);
        if symbol.instance(&design.sheets[current].path).is_some() {
            return design.unit_selection(symbol, current);
        }
        match (0..design.sheets.len()).rev().find(|&s| design.sheets[s].screen == screen) {
            Some(last) => design.unit_selection(symbol, last),
            None => symbol.unit,
        }
    }

    pub(super) fn test_off_grid_endpoints(&mut self) {
        let grid = self.settings.connection_grid_size;
        let off = |p: V2| p.x % grid != 0 || p.y % grid != 0;
        let design = self.netlist.design;
        let graph = &self.netlist.graph;
        let mut markers = Vec::new();
        for screen in 0..design.schematic.screens.len() {
            for index in self.screens.items(screen) {
                let item = &design.screen(screen).items[index];
                let whole = ItemRef::whole(screen, index);
                match item {
                    SchItem::Line(line) if line.layer != LineLayer::Notes => {
                        if off(line.start) {
                            markers.push((ErcItem::new(ErcCode::EndpointOffGrid).item(whole), line.start, screen));
                        } else if off(line.end) {
                            markers.push((ErcItem::new(ErcCode::EndpointOffGrid).item(whole), line.end, screen));
                        }
                    }
                    SchItem::BusEntry(entry) => {
                        for point in [entry.position, entry.position + entry.size] {
                            if off(point) {
                                markers.push((ErcItem::new(ErcCode::EndpointOffGrid).item(whole), point, screen));
                            }
                        }
                    }
                    SchItem::Symbol(symbol) => {
                        let Some(first) = graph.table.first[screen][index] else { continue };
                        let unit = self.current_sheet_unit(screen, index);
                        for pin in 0..symbol.pins.len() {
                            let data = graph.table.items[first + pin].pin.as_ref().expect("a pin item has pin data");
                            if unit != 0 && data.unit != 0 && data.unit != unit {
                                continue;
                            }
                            if data.electrical == PinType::Nc {
                                continue;
                            }
                            let position = graph.table.items[first + pin].start;
                            if off(position) {
                                let item = ErcItem::new(ErcCode::EndpointOffGrid).item(ItemRef { screen, index, part: Part::Pin(pin) });
                                markers.push((item, position, screen));
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for (item, position, screen) in markers {
            self.add_marker(item, position, screen);
        }
    }
}
