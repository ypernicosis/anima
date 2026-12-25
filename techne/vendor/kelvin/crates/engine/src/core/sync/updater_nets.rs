// Port of KiCad 10.0.8 pcbnew/netlist_reader/board_netlist_updater.cpp (getNetname, cacheCopperZoneConnections,
// updateComponentPadConnections, updateCopperZoneNets, testConnectivity) and pcbnew/netinfo_list.cpp
// (NETINFO_LIST::RemoveUnusedNets with the BOARD::Remove of each net that BOARD_COMMIT::Push runs).

use std::collections::BTreeSet;

use crate::pcb::board_connected_item::ItemRef;
use crate::pcb::drc::describe::layer_mask_describe;
use crate::pcb::item::Drawing;
use crate::pcb::netlist_reader::{Component, Netlist};
use crate::pcb::track::BoardTrack;
use crate::libeval::units::{EdaDataType, EdaUnits, PCB_IU_SCALE};
use crate::properties::units::message_text_from_value;
use crate::sch::common::unescape_string;

use super::board_netlist_updater::{Fp, ReportRow, Severity, Updater};

impl Updater<'_> {
    fn pad_net_name(&self, fp: Fp, pad: usize) -> String {
        if self.dry_run
            && let Some(name) = self.pad_nets.get(&(fp, pad))
        {
            return name.clone();
        }
        self.net_name(self.fp(fp).pads[pad].net).to_string()
    }

    pub(super) fn cache_copper_zone_connections(&mut self) {
        let Some(connectivity) = self.design.connectivity() else { return };
        for (index, zone) in self.board.zones.iter().enumerate() {
            if !zone.is_on_copper_layer() || zone.is_rule_area {
                continue;
            }
            let pads = connectivity
                .connected_pads(ItemRef::Zone(index as u32))
                .into_iter()
                .filter_map(|item| match item {
                    ItemRef::Pad { footprint, pad } => Some((footprint as usize, pad as usize)),
                    _ => None,
                })
                .collect();
            self.zone_connections.insert(index, pads);
        }
    }

    pub(super) fn update_component_pad_connections(&mut self, fp: Fp, component: &Component) {
        let mut pads: Vec<usize> = (0..self.fp(fp).pads.len()).collect();
        pads.sort_by_key(|&pad| self.fp(fp).pads[pad].uuid);
        let mut pad_netnames: BTreeSet<String> = BTreeSet::new();
        for pad_index in pads {
            let footprint = self.fp(fp);
            let pad = &footprint.pads[pad_index];
            let reference = footprint.reference().to_string();
            let number = pad.number.clone();
            let net = component.net(&number).filter(|net| net.is_valid());
            let (pin_function, pin_type) = net.map_or((String::new(), String::new()), |net| (net.pin_function.clone(), net.pin_type.clone()));
            if !self.dry_run {
                let pad = &mut self.fp_mut(fp).pads[pad_index];
                pad.pin_function = pin_function;
                pad.pin_type = pin_type;
            }
            let footprint = self.fp(fp);
            let pad = &footprint.pads[pad_index];
            let current_net = self.net_name(pad.net).to_string();
            match net {
                Some(net) if pad.is_on_copper_layer() => {
                    let mut net_name = net.net_name.clone();
                    if pad.pin_type.contains("no_connect") {
                        let mut jj = 1;
                        while !pad_netnames.insert(net_name.clone()) || (net_name != net.net_name && self.schematic_net_names.contains(&net_name)) {
                            net_name = format!("{}_{jj}", net.net_name);
                            jj += 1;
                        }
                    }
                    let mut netinfo = self.find_net(&net_name);
                    if let Some(code) = netinfo
                        && !self.dry_run
                        && let Some(current) = self.current.get_mut(code as usize)
                    {
                        *current = true;
                    }
                    if current_net == net_name {
                        continue;
                    }
                    if netinfo.is_none() && self.added_nets.contains(&net_name) {
                        netinfo = Some(-1);
                    }
                    if netinfo.is_none() {
                        if !self.dry_run {
                            self.board.nets.push(net_name.clone());
                            netinfo = Some(self.board.nets.len() as i32 - 1);
                        }
                        self.added_nets.insert(net_name.clone());
                        let message = format!("Add net {}.", unescape_string(&net_name));
                        self.report(ReportRow::new(Severity::Action, "add_net", message).change("", net_name.clone()));
                    }
                    let (old, new) = (unescape_string(&current_net), unescape_string(&net_name));
                    let (kind, message) = if !current_net.is_empty() {
                        self.old_to_new_nets.insert(current_net.clone(), net_name.clone());
                        let message = self.verb(
                            format!("Reconnect {reference} pin {number} from {old} to {new}."),
                            format!("Reconnected {reference} pin {number} from {old} to {new}."),
                        );
                        ("reconnect_pad", message)
                    } else {
                        ("connect_pad", self.verb(format!("Connect {reference} pin {number} to {new}."), format!("Connected {reference} pin {number} to {new}.")))
                    };
                    let row = ReportRow::new(Severity::Action, kind, message).on(self.fp(fp)).change(current_net, net_name.clone());
                    self.report(row);
                    if self.dry_run {
                        self.pad_nets.insert((fp, pad_index), net_name);
                    } else {
                        self.fp_mut(fp).pads[pad_index].net = netinfo.expect("the net exists after the update");
                    }
                }
                _ => {
                    if !current_net.is_empty() {
                        let message = self.verb(format!("Disconnect {reference} pin {number}."), format!("Disconnected {reference} pin {number}."));
                        let row = ReportRow::new(Severity::Action, "disconnect_pad", message).on(footprint).change(current_net, "");
                        self.report(row);
                    } else if pad.is_on_copper_layer() && !number.is_empty() {
                        let message = format!("No net found for component {reference} pad {number} (no pin {number} in symbol).");
                        let row = ReportRow::new(Severity::Warning, "no_net_for_pad", message).on(footprint);
                        self.report(row);
                    }
                    if self.dry_run {
                        self.pad_nets.insert((fp, pad_index), String::new());
                    } else {
                        let pad = &mut self.fp_mut(fp).pads[pad_index];
                        pad.net = 0;
                        pad.pin_function.clear();
                    }
                }
            }
        }
    }

    pub(super) fn update_copper_zone_nets(&mut self, netlist: &Netlist) {
        let netlist_netnames: BTreeSet<String> = netlist.components.iter().flat_map(|component| component.nets.iter().map(|net| net.net_name.clone())).collect();
        for index in 0..self.board.tracks.len() {
            let BoardTrack::Via(via) = &self.board.tracks[index] else { continue };
            let (uuid, original) = (via.uuid, self.net_name(via.net).to_string());
            if netlist_netnames.contains(&original) {
                continue;
            }
            let updated = self.old_to_new_nets.get(&original).cloned().unwrap_or_default();
            let (old, new) = (unescape_string(&original), unescape_string(&updated));
            if updated.is_empty() {
                let row = ReportRow::new(Severity::Warning, "via_unknown_net", format!("Via connected to unknown net ({old})."));
                self.report(row.item(uuid).change(original, ""));
            } else if self.dry_run {
                let row = ReportRow::new(Severity::Action, "reconnect_via", format!("Reconnect via from {old} to {new}."));
                self.report(row.item(uuid).change(original, updated));
            } else if let Some(code) = self.find_net(&updated) {
                if let BoardTrack::Via(via) = &mut self.board.tracks[index] {
                    via.net = code;
                }
                let row = ReportRow::new(Severity::Action, "reconnect_via", format!("Reconnected via from {old} to {new}."));
                self.report(row.item(uuid).change(original, updated));
            }
        }

        let is_in_netlist = |name: &str| netlist_netnames.contains(name) || netlist_netnames.iter().any(|net| name.starts_with(net.as_str()));
        for index in 0..self.board.zones.len() {
            let zone = &self.board.zones[index];
            if !zone.is_on_copper_layer() || zone.is_rule_area {
                continue;
            }
            let original = self.net_name(zone.net).to_string();
            if is_in_netlist(&original) {
                continue;
            }
            let mut updated = String::new();
            for &(footprint, pad) in self.zone_connections.get(&index).into_iter().flatten() {
                let name = self.pad_net_name(Fp::Board(footprint), pad);
                if name != original {
                    updated = name;
                    break;
                }
            }
            if updated.is_empty()
                && let Some(name) = self.old_to_new_nets.get(&original)
            {
                updated = name.clone();
            }
            let zone = &self.board.zones[index];
            let (uuid, zone_name) = (zone.uuid, zone.name.clone());
            let (old, new) = (unescape_string(&original), unescape_string(&updated));
            if updated.is_empty() {
                let message = if !zone_name.is_empty() {
                    format!("Copper zone '{zone_name}' has no pads connected.")
                } else {
                    let layers = layer_mask_describe(&self.board, zone.layers);
                    let corner = zone.outline.first().and_then(|chain| chain.points.first()).copied().unwrap_or_default();
                    let text = |value: i32| message_text_from_value(&PCB_IU_SCALE, EdaUnits::Mm, f64::from(value), true, EdaDataType::Distance);
                    format!("Copper zone on {layers} at ({}, {}) has no pads connected to net \"{original}\".", text(corner.x), text(corner.y))
                };
                self.report(ReportRow::new(Severity::Warning, "zone_no_pads", message).item(uuid).change(original, ""));
            } else if self.dry_run {
                let message = if !zone_name.is_empty() {
                    format!("Reconnect copper zone '{zone_name}' from {old} to {new}.")
                } else {
                    format!("Reconnect copper zone from {old} to {new}.")
                };
                self.report(ReportRow::new(Severity::Action, "reconnect_zone", message).item(uuid).change(original, updated));
            } else if let Some(code) = self.find_net(&updated) {
                self.board.zones[index].net = code;
                let message = if !zone_name.is_empty() {
                    format!("Reconnected copper zone '{zone_name}' from {old} to {new}.")
                } else {
                    format!("Reconnected copper zone from {old} to {new}.")
                };
                self.report(ReportRow::new(Severity::Action, "reconnect_zone", message).item(uuid).change(original, updated));
            }
        }
    }

    pub(super) fn test_connectivity(&mut self, netlist: &Netlist, footprint_map: &[Option<Fp>]) {
        for (component, fp) in netlist.components.iter().zip(footprint_map) {
            let Some(fp) = *fp else { continue };
            for net in &component.nets {
                let footprint = self.fp(fp);
                let fpid = footprint.fpid.format();
                let row = if net.pin_name.is_empty() {
                    let message = format!("Symbol {} has pins with no number.  These pins can not be matched to pads in {fpid}.", component.reference);
                    ReportRow::new(Severity::Error, "pin_without_number", message)
                } else if !footprint.pads.iter().any(|pad| pad.number == net.pin_name) {
                    let message = format!("{} pad {} not found in {fpid}.", component.reference, net.pin_name);
                    ReportRow::new(Severity::Error, "pad_not_found", message)
                } else {
                    continue;
                };
                let row = row.on(footprint);
                self.report(row);
            }
        }
    }

    pub(super) fn remove_unused_nets(&mut self) {
        let stale = |current: &[bool], net: i32| usize::try_from(net).ok().and_then(|code| current.get(code)).is_some_and(|current| !current);
        let current = std::mem::take(&mut self.current);
        for track in &mut self.board.tracks {
            let net = match track {
                BoardTrack::Track(track) => &mut track.net,
                BoardTrack::Via(via) => &mut via.net,
            };
            if stale(&current, *net) {
                *net = 0;
            }
        }
        for footprint in &mut self.board.footprints {
            for pad in &mut footprint.pads {
                if stale(&current, pad.net) {
                    pad.net = 0;
                }
            }
        }
        for zone in &mut self.board.zones {
            if stale(&current, zone.net) {
                zone.net = 0;
            }
        }
        for drawing in &mut self.board.drawings {
            let net = match drawing {
                Drawing::Shape(shape) => &mut shape.net,
                Drawing::TextBox(text_box) => &mut text_box.net,
                _ => continue,
            };
            if stale(&current, *net) {
                *net = 0;
            }
        }
        self.current = current;
    }
}
