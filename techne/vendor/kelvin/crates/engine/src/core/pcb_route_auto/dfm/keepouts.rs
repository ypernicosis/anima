use crate::core::pcb_route_limits::ViaBan;
use crate::pcb::track::{Track, Via};

use crate::geom::{V2, rtree::RTree};
use crate::pcb::board::Board;
use crate::pcb::item_bbox::text_bbox;
use crate::pcb::layer::{B_SILKS, F_SILKS};
use crate::pcb::pad::PadAttrib;
use crate::pcb::text::FieldId;

pub(in crate::core) struct Keepouts {
    silk: RTree<usize, i32>,
    holes: Vec<(V2, i32)>,
}

impl Keepouts {
    pub(in crate::core) fn new(board: &Board) -> Self {
        let mut result = Keepouts {
            silk: RTree::new(),
            holes: Vec::new(),
        };
        for footprint in &board.footprints {
            for field in footprint.fields.iter().filter(|f| matches!(f.id, FieldId::Reference | FieldId::Value)) {
                let text = &field.text;
                if text.base.visible && matches!(text.layer, F_SILKS | B_SILKS) && !text.base.text.is_empty() {
                    let area = text_bbox(board, Some(footprint), text).inflated_by(100_000);
                    result.silk.insert([area.left(), area.top()], [area.right(), area.bottom()], 0);
                }
            }
            for pad in &footprint.pads {
                let drill = pad.padstack.drill.size;
                if pad.attribute == PadAttrib::Npth || footprint.reference().starts_with('H') && drill.x > 0 {
                    result.holes.push((pad.pos, drill.x.max(drill.y) / 2 + 500_000));
                }
            }
        }
        result
    }

    pub(in crate::core) fn extra(&self, at: V2) -> u32 {
        let silk = self.silk.search([at.x, at.y], [at.x, at.y], |_| false) > 0;
        let hole = self.holes.iter().any(|&(p, r)| (at - p).squared_euclidean_norm() < i64::from(r) * i64::from(r));
        6 * u32::from(silk) + 8 * u32::from(hole)
    }
}

pub(super) fn sites(board: &Board, keepouts: &Keepouts, via: &Via, tracks: &[&Track]) -> Vec<super::Edit> {
    if keepouts.extra(via.pos) == 0 {
        return Vec::new();
    }
    let legs: Vec<_> = tracks.iter().copied().filter(|t| t.start == via.pos || t.end == via.pos).collect();
    if legs.len() != 2 || legs[0].layer == legs[1].layer {
        return Vec::new();
    }
    if board.tracks.iter().any(|item| {
        matches!(item, crate::pcb::track::BoardTrack::Track(t) if t.net == via.net && !legs.iter().any(|leg| leg.uuid == t.uuid)
            && via.is_on_layer(t.layer, board) && t.hit_test(via.pos, via.width(t.layer) / 2))
    }) {
        return Vec::new();
    }
    let mut stripped = board.clone();
    stripped.tracks.retain(|t| t.uuid() != via.uuid);
    let diameter = via.width(legs[0].layer);
    let ban = ViaBan::of(&stripped, &[], diameter, via.padstack.drill.size.x, 0);
    let mut sites = Vec::new();
    for x in -5..=5 {
        for y in -5..=5 {
            let r = x * x + y * y;
            if r > 0 && r <= 25 {
                sites.push((r, x, y))
            }
        }
    }
    sites.sort_unstable();
    let mut edits = Vec::new();
    for (_, x, y) in sites {
        let pos = via.pos + V2::new(x * 100_000, y * 100_000);
        if keepouts.extra(pos) > 0 || !ban.clear(pos) {
            continue;
        }
        let mut changed = Vec::new();
        for &leg in &legs {
            let mut track = leg.clone();
            if track.start == via.pos {
                track.start = pos
            } else {
                track.end = pos
            }
            changed.push(track);
        }
        if changed.iter().any(|t| t.start == t.end) {
            continue;
        }
        edits.push(super::Edit {
            tee: None,
            pass: "keepouts",
            tracks: changed,
            remove: [via.uuid, legs[0].uuid, legs[1].uuid].into(),
            via: Some(Via { pos, ..via.clone() }),
        });
    }
    edits
}
