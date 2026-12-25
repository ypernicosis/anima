// Port of KiCad 10.0.8 pcbnew/specctra_import_export/specctra_import.cpp (scale, mapPt, makeTRACK, makeARC, makeVIA, FromSESSION, ImportSpecctraSession).

use std::collections::HashSet;
use std::fmt;

use crate::core::pcb_item::move_footprint;
use crate::geom::trigo::calc_arc_mid;
use crate::geom::V2;
use crate::pcb::board::Board;
use crate::pcb::connectivity::build_connectivity;
use crate::pcb::footprint::Footprint;
use crate::pcb::footprint_flip::flip_footprint;
use crate::pcb::footprint_rotate::set_footprint_orientation;
use crate::pcb::layer::{Lset, PcbLayerId, B_CU, F_CU};
use crate::pcb::net_settings::NetSettings;
use crate::pcb::track::{BoardTrack, Track, Via, ViaType, UNDEFINED_DRILL_DIAMETER};
use crate::pcb::trigo::EdaAngle;
use crate::pcb::units::{ki_round, IU_PER_MM};
use crate::project::project_file::ProjectFile;
use crate::kiid::Kiid;

use super::export::locked_by_group;
use super::library::Padstack;
use super::model::{Path, Point, Qarc, ShapeDescriptor, UnitRes};
use super::network::{Wire, WireVia};
use super::session::Session;
use super::tokens::T;
use super::{ParseError, SpecctraDb};

#[derive(Debug)]
pub enum SessionError {
    Parse(ParseError),
    MissingSection(&'static str),
    UnportedRotation(String),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::Parse(error) => error.fmt(f),
            SessionError::MissingSection(section) => write!(f, "Session file is missing the \"{section}\" section"),
            SessionError::UnportedRotation(reference) => write!(f, "{reference}: the rotation of a text box, target, image, table or barcode is not ported"),
        }
    }
}

impl std::error::Error for SessionError {}

pub fn import_specctra_session(board: &mut Board, project: Option<&ProjectFile>, text: &str) -> Result<usize, SessionError> {
    let mut db = SpecctraDb::default();
    db.load_session(text).map_err(SessionError::Parse)?;
    let session = db.session.as_ref().expect("LoadSESSION sets the session");
    let skipped = from_session(board, project, session)?;
    build_connectivity(board);
    Ok(skipped)
}

fn scale(distance: f64, resolution: &UnitRes) -> i32 {
    let factor = match resolution.units {
        T::mil => 25.4e3,
        T::cm => 1e7,
        T::mm => 1e6,
        T::um => 1e3,
        _ => 25.4e6,
    };
    ki_round(factor * distance / f64::from(resolution.value))
}

fn map_pt(point: Point, resolution: &UnitRes) -> V2 {
    V2::new(scale(point.x, resolution), -scale(point.y, resolution))
}

struct SkippedItem;

struct SessionImporter<'a> {
    layer_ids: Vec<String>,
    pcb_layer2kicad: Vec<PcbLayerId>,
    copper_layer_count: i32,
    route_resolution: &'a UnitRes,
}

impl SessionImporter<'_> {
    fn find_layer_name(&self, layer_name: &str) -> Result<usize, SkippedItem> {
        self.layer_ids.iter().position(|name| name == layer_name).ok_or(SkippedItem)
    }

    fn make_track(&self, wire: &Wire, path: &Path, point_index: usize, net_code: i32) -> Result<BoardTrack, SkippedItem> {
        let layer_ndx = self.find_layer_name(&path.layer_id)?;
        Ok(BoardTrack::Track(Track {
            start: map_pt(path.points[point_index], self.route_resolution),
            mid: None,
            end: map_pt(path.points[point_index + 1], self.route_resolution),
            width: scale(path.aperture_width, self.route_resolution),
            layer: self.pcb_layer2kicad[layer_ndx],
            has_solder_mask: false,
            local_solder_mask_margin: None,
            net: net_code,
            locked: wire.wire_type == T::fix,
            uuid: Kiid::random(),
        }))
    }

    fn make_arc(&self, wire: &Wire, qarc: &Qarc, net_code: i32) -> Result<BoardTrack, SkippedItem> {
        let layer_ndx = self.find_layer_name(&qarc.layer_id)?;
        let start = map_pt(qarc.vertex[0], self.route_resolution);
        let end = map_pt(qarc.vertex[1], self.route_resolution);
        Ok(BoardTrack::Track(Track {
            start,
            mid: Some(calc_arc_mid(start, end, map_pt(qarc.vertex[2], self.route_resolution), true)),
            end,
            width: scale(qarc.aperture_width, self.route_resolution),
            layer: self.pcb_layer2kicad[layer_ndx],
            has_solder_mask: false,
            local_solder_mask_margin: None,
            net: net_code,
            locked: wire.wire_type == T::fix,
            uuid: Kiid::random(),
        }))
    }

    fn make_via(&self, wire_via: &WireVia, padstack: &Padstack, point: Point, net_code: i32, via_drill_default: i32) -> Result<BoardTrack, SkippedItem> {
        let padstack_id = &padstack.padstack_id;
        let mut drill_diam_iu = -1;
        if let Some(colon) = padstack_id.find(':') {
            let drill_start_ndx = colon + 1;
            if let Some(drill_end_ndx) = padstack_id.rfind('_') {
                let diam_txt = padstack_id.get(drill_start_ndx..drill_end_ndx).unwrap_or("");
                let drill_um = leading_float(diam_txt);
                drill_diam_iu = (drill_um * (IU_PER_MM / 1000.0)) as i32;
                if drill_diam_iu == via_drill_default {
                    drill_diam_iu = UNDEFINED_DRILL_DIAMETER;
                }
            }
        }

        let circle_of = |index: usize| match &padstack.kids[index].shape {
            Some(ShapeDescriptor::Circle(circle)) => Ok(circle),
            _ => Err(SkippedItem),
        };
        let shape_count = padstack.kids.len();
        if shape_count == 0 {
            return Err(SkippedItem);
        }

        let mut via = Via::new();
        via.pos = map_pt(point, self.route_resolution);
        via.padstack.drill.size = V2::new(drill_diam_iu, drill_diam_iu);
        let (via_type, top, bottom, via_diam) = if shape_count == 1 || shape_count as i32 == self.copper_layer_count {
            (ViaType::Through, F_CU, B_CU, scale(circle_of(0)?.diameter, self.route_resolution))
        } else {
            let mut top_layer_ndx: i64 = -1;
            let mut bot_layer_ndx: i64 = i64::from(i32::MAX);
            for index in 0..shape_count {
                let layer_ndx = self.find_layer_name(&circle_of(index)?.layer_id)? as i64;
                top_layer_ndx = top_layer_ndx.max(layer_ndx);
                bot_layer_ndx = bot_layer_ndx.min(layer_ndx);
            }
            let count = i64::from(self.copper_layer_count);
            let via_type = if (top_layer_ndx == 0 && bot_layer_ndx == 1) || (top_layer_ndx == count - 2 && bot_layer_ndx == count - 1) {
                ViaType::Micro
            } else if top_layer_ndx > 0 && bot_layer_ndx < count - 1 {
                ViaType::Buried
            } else {
                ViaType::Blind
            };
            let top = self.pcb_layer2kicad[top_layer_ndx.max(0) as usize];
            let bottom = self.pcb_layer2kicad[bot_layer_ndx as usize];
            (via_type, top, bottom, scale(circle_of(0)?.diameter, self.route_resolution))
        };
        via.via_type = via_type;
        via.padstack.copper_layer_mut(F_CU).shape.size = V2::new(via_diam, via_diam);
        via.padstack.drill.start = top;
        via.padstack.drill.end = bottom;
        via.sanitize_layers(self.copper_layer_count);
        via.net = net_code;
        via.locked = wire_via.via_type == T::fix;
        Ok(BoardTrack::Via(via))
    }
}

fn leading_float(text: &str) -> f64 {
    let text = text.trim_start();
    let bytes = text.as_bytes();
    let mut end = usize::from(bytes.first() == Some(&b'-'));
    let digits = |from: usize| bytes[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    let integer = digits(end);
    end += integer;
    let mut fraction = 0;
    if bytes.get(end) == Some(&b'.') {
        fraction = digits(end + 1);
        if integer + fraction > 0 {
            end += 1 + fraction;
        }
    }
    if integer + fraction == 0 {
        return 0.0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    text[..end].parse().unwrap_or(0.0)
}

fn find_net(board: &Board, net_name: &str) -> i32 {
    board.nets.iter().position(|name| name == net_name).map_or(0, |code| code as i32)
}

fn is_locked(track: &BoardTrack, locked_by_group: &HashSet<Kiid>) -> bool {
    let own = match track {
        BoardTrack::Track(track) => track.locked,
        BoardTrack::Via(via) => via.locked,
    };
    own || locked_by_group.contains(&track.uuid())
}

fn from_session(board: &mut Board, project: Option<&ProjectFile>, session: &Session) -> Result<usize, SessionError> {
    let route = session.route.as_ref().ok_or(SessionError::MissingSection("routes"))?;
    let library = route.library.as_ref().ok_or(SessionError::MissingSection("library_out"))?;

    let locked_by_group = locked_by_group(board);
    let mut tracks = Vec::new();
    let mut deleted = HashSet::new();
    for track in std::mem::take(&mut board.tracks).into_inner() {
        if is_locked(&track, &locked_by_group) {
            tracks.push(track);
        } else {
            deleted.insert(track.uuid());
        }
    }
    for group in &mut board.groups {
        group.members.retain(|member| !deleted.contains(member));
    }
    for generator in &mut board.generators {
        generator.members.retain(|member| !deleted.contains(member));
    }

    let pcb_layer2kicad = Lset::all_cu_mask(board.copper_layer_count).cu_stack();
    let layer_ids = pcb_layer2kicad.iter().map(|&layer| board.layer_name(layer)).collect();
    let default_resolution = UnitRes::new(T::resolution);
    let mut skipped = 0;

    if let Some(placement) = &session.placement {
        let resolution = placement.unit.as_ref().unwrap_or(&default_resolution);
        for place in placement.components.iter().flat_map(|component| &component.places) {
            let Some(index) = board.footprints.iter().position(|footprint| footprint.reference() == place.component_id) else {
                skipped += 1;
                continue;
            };
            if !place.has_vertex {
                continue;
            }
            let (orientation, side_layer) = match place.side {
                T::front => (place.rotation, F_CU),
                T::back => (place.rotation + 180.0, B_CU),
                _ => continue,
            };
            let mut footprint = std::mem::replace(&mut board.footprints[index], Footprint::new().into()).into_inner();
            let delta = map_pt(place.vertex, resolution) - footprint.pos;
            move_footprint(&mut footprint, delta);
            if footprint.layer != side_layer {
                flip_footprint(board, &mut footprint);
            }
            let rotated = set_footprint_orientation(&mut footprint, EdaAngle(orientation), board.design.max_error);
            let reference = footprint.reference().to_string();
            board.footprints[index] = footprint.into();
            if !rotated {
                return Err(SessionError::UnportedRotation(reference));
            }
        }
    }

    let importer = SessionImporter {
        layer_ids,
        pcb_layer2kicad,
        copper_layer_count: board.copper_layer_count,
        route_resolution: route.resolution.as_ref().unwrap_or(&default_resolution),
    };
    let via_drill_default = NetSettings::load(project, &board.legacy).default_net_class.via_drill.value.unwrap_or(-1);

    for net_out in &route.net_outs {
        let net_code = if net_out.net_id.is_empty() { 0 } else { find_net(board, &net_out.net_id) };

        for wire in &net_out.wires {
            match &wire.shape {
                Some(ShapeDescriptor::Path(path)) if path.kind == T::path => {
                    for point_index in 0..path.points.len().saturating_sub(1) {
                        match importer.make_track(wire, path, point_index, net_code) {
                            Ok(track) => tracks.push(track),
                            Err(SkippedItem) => {
                                skipped += 1;
                                break;
                            }
                        }
                    }
                }
                Some(ShapeDescriptor::Qarc(qarc)) => match importer.make_arc(wire, qarc, net_code) {
                    Ok(arc) => tracks.push(arc),
                    Err(SkippedItem) => skipped += 1,
                },
                _ => {}
            }
        }

        for wire_via in &net_out.wire_vias {
            let Some(padstack) = library.find_padstack(&wire_via.padstack_id) else {
                skipped += 1;
                continue;
            };
            for &vertex in &wire_via.vertexes {
                match importer.make_via(wire_via, padstack, vertex, net_code, via_drill_default) {
                    Ok(via) => tracks.push(via),
                    Err(SkippedItem) => {
                        skipped += 1;
                        break;
                    }
                }
            }
        }
    }

    tracks.reverse();
    board.tracks = tracks.into();
    Ok(skipped)
}
