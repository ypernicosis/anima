// Port of KiCad 10.0.8 pcbnew/router/pns_logger.h and pns_logger.cpp.

use std::collections::BTreeSet;

use crate::geom::V2;
use crate::kiid::Kiid;

use super::pns_item::ItemRef;
use super::pns_router::RouterIface;
use super::pns_sizes_settings::SizesSettings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventType {
    StartRoute = 0,
    StartDrag,
    Fix,
    Move,
    Abort,
    ToggleVia,
    Unfix,
    StartMultidrag,
}

impl EventType {
    fn from_i32(v: i32) -> EventType {
        match v {
            1 => EventType::StartDrag,
            2 => EventType::Fix,
            3 => EventType::Move,
            4 => EventType::Abort,
            5 => EventType::ToggleVia,
            6 => EventType::Unfix,
            7 => EventType::StartMultidrag,
            _ => EventType::StartRoute,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventEntry {
    pub p: V2,
    pub event_type: EventType,
    pub uuids: Vec<Kiid>,
    pub sizes: SizesSettings,
    pub layer: i32,
}

impl Default for EventEntry {
    fn default() -> EventEntry {
        EventEntry { p: V2::ZERO, event_type: EventType::StartRoute, uuids: Vec::new(), sizes: SizesSettings::default(), layer: 0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Logger {
    events: Vec<EventEntry>,
}

fn wx_atoi(token: Option<&str>) -> i32 {
    let token = token.unwrap_or("").trim_start();
    let end = token
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))))
        .map(|(i, _)| i)
        .unwrap_or(token.len());
    token[..end].parse().unwrap_or(0)
}

impl Logger {
    pub fn new() -> Logger {
        Logger::default()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    pub fn log_m(&mut self, evt: EventType, pos: V2, items: &[Option<ItemRef<'_>>], sizes: Option<&SizesSettings>, layer: i32) {
        let mut ent = EventEntry { event_type: evt, p: pos, layer, ..EventEntry::default() };
        if let Some(sizes) = sizes {
            ent.sizes = sizes.clone();
        }
        for item in items.iter().flatten() {
            if let Some(parent) = item.parent() {
                ent.uuids.push(parent.uuid);
            }
        }
        self.events.push(ent);
    }

    pub fn log(&mut self, evt: EventType, pos: V2, item: Option<ItemRef<'_>>, sizes: Option<&SizesSettings>, layer: i32) {
        self.log_m(evt, pos, &[item], sizes, layer);
    }

    pub fn get_events(&self) -> &[EventEntry] {
        &self.events
    }

    pub fn format_log_file_as_string(
        mode: i32,
        added_items: &[ItemRef<'_>],
        removed_items: &BTreeSet<Kiid>,
        heads: &[ItemRef<'_>],
        events: &[EventEntry],
        iface: Option<&dyn RouterIface>,
    ) -> String {
        let mut result = format!("mode {mode}\n");
        for evt in events {
            result += &Logger::format_event(evt);
        }
        for uuid in removed_items {
            result += &format!("removed {uuid}\n");
        }
        for item in added_items {
            result += &format!("added {}\n", item.format(iface));
        }
        for item in heads {
            result += &format!("head {}\n", item.format(iface));
        }
        result
    }

    pub fn format_event(event: &EventEntry) -> String {
        let mut s = format!(
            "event {} {} {} {} {} ",
            event.p.x,
            event.p.y,
            event.event_type as i32,
            event.layer,
            event.uuids.len()
        );
        for uuid in &event.uuids {
            s += &format!("{uuid} ");
        }
        s += &format!(
            "{} {} {} {} {} {} {}",
            event.sizes.track_width,
            event.sizes.via_diameter,
            event.sizes.via_drill,
            if event.sizes.track_width_is_explicit { 1 } else { 0 },
            event.sizes.get_layer_bottom(),
            event.sizes.get_layer_top(),
            event.sizes.via_type as i32
        );
        s += "\n";
        s
    }

    pub fn parse_event(line: &str) -> EventEntry {
        let mut tokens = line.split_whitespace();
        if tokens.next() != Some("event") {
            return EventEntry::default();
        }
        let mut evt = EventEntry::default();
        evt.p.x = wx_atoi(tokens.next());
        evt.p.y = wx_atoi(tokens.next());
        evt.event_type = EventType::from_i32(wx_atoi(tokens.next()));
        evt.layer = wx_atoi(tokens.next());
        let n_uuids = wx_atoi(tokens.next());
        for _ in 0..n_uuids {
            evt.uuids.push(Kiid::parse(tokens.next().unwrap_or("")).unwrap_or_else(Kiid::random));
        }
        evt
    }
}
