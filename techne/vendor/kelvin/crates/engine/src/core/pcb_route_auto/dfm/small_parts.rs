use super::{Edit, Spec};
use crate::core::pcb_route_limits::apart;
use crate::pcb::board::Board;
use crate::pcb::pad::PadAttrib;
use crate::pcb::track::{BoardTrack, Track};

pub(super) fn narrow(board: &Board, track: &Track, spec: &mut Spec, asymmetric: &mut std::collections::BTreeSet<(String, i32)>) -> Option<Edit> {
    let layer = track.layer;
    for part in &board.footprints {
        let [a, b] = part.pads.as_slice() else { continue };
        if apart(a.pos, b.pos) > 2_800_000.0
            || !part.pads.iter().all(|p| {
                let size = p.size(layer);
                p.attribute == PadAttrib::Smd && p.is_on_layer(layer) && size.x.max(size.y) <= 1_400_000
            })
        {
            continue;
        }
        let attaches = |p: &crate::pcb::pad::Pad| p.net == track.net && (track.start == p.pos || track.end == p.pos);
        let (source, other) = if attaches(a) {
            (a, b)
        } else if attaches(b) {
            (b, a)
        } else {
            continue;
        };
        let poured = |p: &crate::pcb::pad::Pad| {
            board
                .zones
                .iter()
                .any(|z| z.net == p.net && z.is_filled && z.hit_test_filled_area(layer, p.pos, 0))
        };
        if poured(source) != poured(other) {
            asymmetric.insert((part.reference().to_owned(), track.net));
            continue;
        }
        let Some(width) = board
            .tracks
            .iter()
            .filter_map(|t| match t {
                BoardTrack::Track(t) if t.layer == layer && t.net == other.net && (t.start == other.pos || t.end == other.pos) => Some(t.width),
                _ => None,
            })
            .max() else { continue };
        let sizes = spec.sizes(track.net, layer, source.pos);
        let width = width.max(sizes.width);
        if sizes.explicit_width || i64::from(track.width) * 5 <= i64::from(width) * 6 {
            continue;
        }
        let (neck, trunk) = super::super::power::split_entry(track, source.pos, width, 500_000.0)?;
        if source.hit_test_on_layer(neck.end, 0, layer, board.design.max_error) {
            continue;
        }
        return Some(Edit {
            tee: None,
            pass: "small_parts",
            via: None,
            remove: [track.uuid].into(),
            tracks: vec![neck, trunk],
        });
    }
    None
}
