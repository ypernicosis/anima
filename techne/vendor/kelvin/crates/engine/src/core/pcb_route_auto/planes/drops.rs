use crate::core::pcb_route_auto::{Connection, Layers, PAD_ERROR, Plan, Worlds};
use crate::core::pcb_route_connect::STOPPED;
use crate::core::pcb_route_limits::{CopperIds, ViaBan, apply_to_board, written};
use crate::core::pcb_route_verify::{PLACEMENT, SIZES, window::Window};
use crate::geom::V2;
use crate::geom::box2::Box2I;
use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::board_connected_item::{Item, ItemRef};
use crate::pcb::layer::{B_CU, F_CU};
use crate::pcb::track::{BoardTrack, Track, Via};
use crate::router::pns_kicad_iface::{BoardChange, net_handle};

use super::CELL;

pub(in crate::core::pcb_route_auto) fn drop_to_plane(
    worlds: &mut Worlds,
    board: &Board,
    connection: &Connection,
    layers: &Layers,
    plan: &Plan,
    preferred: Option<i32>,
) -> Result<Vec<BoardChange>, String> {
    let ItemRef::Zone(index) = connection.target else { unreachable!() };
    let zone = &board.zones[index as usize];
    let Item::Pad(pad) = board.item(connection.source) else { unreachable!() };
    let net = connection.net;
    let from = pad.pos;
    let fail = |why: &str| format!("NoPlaneSite: {why} by {} at ({:.3}, {:.3}) mm", board.net_name(net), f64::from(from.x) / 1e6, f64::from(from.y) / 1e6);
    if !layers.vias {
        return Err(fail("a through via is required"));
    }
    let layer = *layers.source.first().ok_or_else(|| fail("no pad layer"))?;
    let spec = worlds.rules.expect("a planned connection has a spec");
    let sizes = spec.borrow_mut().sizes(net, layer, from);
    let width = plan.net_intent(net).map_or(sizes.width, |i| i.width(sizes.width)).max(worlds.tool.board_min_track_width());
    let diameter = sizes.via_diameter;
    let drill = sizes.via_drill;
    let keepout = ViaBan::of(board, &worlds.kept, diameter, drill, worlds.tool.hole_to_hole_min());
    let target: Vec<_> = zone.fills.keys().filter(|to| layers.target.contains(to) && **to != layer).map(|&to| zone.fill_poly_set(to)).collect();
    let mut sites: Vec<_> = (-10_i32..=10)
        .flat_map(|x| (-10_i32..=10).map(move |y| (x * x + y * y, x, y)))
        .filter(|&(d, _, _)| d > 0 && d <= 100)
        .collect();
    sites.sort_unstable();
    let mut reason = "no fill within 2.5 mm";
    let width = width.max(preferred.unwrap_or_default());
    for (d, x, y) in sites {
        if worlds.job.cancelled() {
            return Err(STOPPED.into());
        }
        let Some(px) = from.x.checked_add(x * CELL) else { continue };
        let Some(py) = from.y.checked_add(y * CELL) else { continue };
        let at = V2::new(px, py);
        if !target.iter().any(|fill| fill.contains(at, -1, 0, false)) {
            continue;
        }
        if d > 36 {
            reason = "no filled site within a 1.5 mm stub";
            break;
        }
        if pad.hit_test(at, diameter / 2, PAD_ERROR) || !keepout.clear(at) {
            reason = "the nearest via would touch a pad, hole or connector";
            continue;
        }
        if !spec.borrow_mut().allows_via(net, at) || !worlds.tool.via_free(at, net_handle(net), diameter, drill) {
            reason = "a via would break the rules";
            continue;
        }
        let offset = match (x,y) {
            (0,_) | (_,0) => V2::default(),
            _ if x.abs() > y.abs() => V2::new(x.signum() * (x.abs() - y.abs()) * CELL, 0),
            _ => V2::new(0, y.signum() * (y.abs() - x.abs()) * CELL),
        };
        let start = from + offset;
        if !pad.hit_test(start, 0, PAD_ERROR) || !worlds.tool.segment_free(start, at, layer, net_handle(net), width) {
            reason = "the pad stub is blocked";
            continue;
        }
        let stub =
            Track { start, end: at, mid: None, width, layer, net, locked: false, has_solder_mask: false, local_solder_mask_margin: None, uuid: Kiid::NIL };
        let mut via = Via { pos: at, net, ..Via::new() };
        via.padstack.copper_layer_mut(F_CU).shape.size = V2::new(diameter, diameter);
        via.padstack.drill.start = F_CU;
        via.padstack.drill.end = B_CU;
        via.padstack.drill.size = V2::new(drill, drill);
        let mut ids = CopperIds::new(board, &worlds.kept);
        let changes: Vec<_> = [BoardTrack::Track(stub), BoardTrack::Via(via)]
            .into_iter()
            .map(|mut item| {
                ids.assign(&mut item);
                BoardChange::Add { item, group: None }
            })
            .collect();
        let mut candidate = board.clone();
        apply_to_board(&mut candidate, &worlds.kept);
        apply_to_board(&mut candidate, &changes);
        let window = Window::new(&candidate, worlds.inputs);
        let rect = Box2I::by_corners(from, at).inflated_by(width.max(diameter));
        let codes: Vec<_> = PLACEMENT.into_iter().chain(SIZES).collect();
        let check = window.check_edit(rect, &codes, worlds.job)?;
        if check.iter().any(|v| changes.iter().filter_map(written).any(|track| v.items.contains(&track.uuid()))) {
            reason = "the stub or via fails the local design rules";
            continue;
        }
        worlds.kept.extend_from_slice(&changes);
        worlds.rebuild()?;
        return Ok(changes);
    }
    Err(fail(reason))
}
