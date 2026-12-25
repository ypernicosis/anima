use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::geom::V2;
use crate::pcb::board::Board;
use crate::router::pns_kicad_iface::{BoardChange, net_handle};

use super::job::Job;
use super::pcb_route::RouterInputs;
use super::pcb_route_auto::{Connection, layers_of};
use super::pcb_route_limits::apply_to_board;

const ESCAPE_REACH: f64 = 800_000.0;
const VIA_REACH: i32 = 1_500_000;
const VIA_GRID: i32 = 250_000;

pub(super) fn explain(inputs: &RouterInputs, base: &Board, kept: &[BoardChange], connections: &[Connection], failed: &BTreeMap<usize, String>, job: &Job) -> BTreeMap<usize, Value> {
    let mut board = base.clone();
    apply_to_board(&mut board, kept);
    let Ok(mut tool) = inputs.build(&board) else { return BTreeMap::new() };
    tool.use_command_settings();
    let copper = board.enabled_layers.cu_stack();
    let mut found = BTreeMap::new();
    for &index in failed.keys() {
        if job.cancelled() {
            break;
        }
        let connection = &connections[index];
        let net = net_handle(connection.net);
        let layers = layers_of(&board, connection.source);
        tool.reset_sizes();
        tool.set_active_layer(layers.first().copied().unwrap_or(copper[0]));
        let started = tool.start(connection.from, net).is_ok();
        let (width, diameter, drill) = tool.route_sizes();
        tool.abort();
        if !started {
            found.insert(index, json!({ "pad_start": false }));
            continue;
        }
        let mut ends = Vec::new();
        for (at, item) in [(connection.from, connection.source), (connection.to, connection.target)] {
            let pad_layers = layers_of(&board, item);
            let mut free_layers = Vec::new();
            for &layer in &pad_layers {
                let open = (0..8).any(|k| {
                    let angle = f64::from(k) * std::f64::consts::FRAC_PI_4;
                    let to = V2::new((f64::from(at.x) + ESCAPE_REACH * angle.cos()).round() as i32, (f64::from(at.y) + ESCAPE_REACH * angle.sin()).round() as i32);
                    tool.segment_free(at, to, layer, net, width)
                });
                if open {
                    free_layers.push(layer.0);
                }
            }
            let mut via_sites = 0;
            let mut dx = -VIA_REACH;
            while dx <= VIA_REACH {
                let mut dy = -VIA_REACH;
                while dy <= VIA_REACH {
                    if tool.via_free(V2::new(at.x + dx, at.y + dy), net, diameter, drill) {
                        via_sites += 1;
                    }
                    dy += VIA_GRID;
                }
                dx += VIA_GRID;
            }
            ends.push(json!({ "escape_layers": free_layers, "pad_layers": pad_layers.iter().map(|layer| layer.0).collect::<Vec<_>>(), "via_sites": via_sites }));
        }
        found.insert(index, json!({ "start": ends[0], "end": ends[1] }));
    }
    found
}

pub(super) fn diagnose(board: &Board, plan: &super::pcb_route_auto::Plan, index: usize, spec: &mut super::pcb_route_spec::Spec, entry: &mut Value) {
    use super::pcb_route_fix::{FailureKind, fix_for};
    use super::pcb_route_report::FailureDiagnostic;
    use super::pcb_route_why::item_name;
    use crate::kiid::Kiid;
    use crate::pcb::expr::item::find_by_uuid;

    let connection = &plan.connections[index];
    let layers = &plan.layers_for[index];
    let neck = &entry["neck"];
    let at = match (neck["at"][0].as_i64(), neck["at"][1].as_i64()) {
        (Some(x), Some(y)) => V2::new(x as i32, y as i32),
        _ => connection.from,
    };
    let layer = match neck["layer"].as_str() {
        Some(name) => board.enabled_layers.cu_stack().into_iter().find(|&id| board.layer_name(id) == name),
        None => layers.source.first().copied(),
    };
    let via = neck["via"] == true;
    let reason = entry["reason"].as_str().unwrap_or_default();
    let mut d = FailureDiagnostic::new(reason, neck, at, layer.filter(|_| !via).map(|id| board.layer_name(id)));
    let uuid = neck["blocker_uuid"].as_str().and_then(Kiid::parse);
    let item = uuid.and_then(|id| find_by_uuid(board, &id));
    if let Some(id) = uuid.filter(|_| item.is_some()) {
        d.identify(item_name(board, id));
    } else if let Some(name) = neck["blocker_net"].as_str() {
        d.identify(name.to_owned());
    }
    let mut explicit_width = false;
    let mut classes = None;
    if let Some(layer) = layer
        && (!neck.is_null() || reason.starts_with("the start point has no room"))
    {
        let sizes = spec.sizes(connection.net, layer, at);
        explicit_width = sizes.explicit_width;
        if let Some(rule) = spec.forbidden_by(connection.net, layer, at, via) {
            d.kind = FailureKind::RuleForbids;
            d.identify(rule);
        } else if let (Some(width), Some(short)) = (neck["width_nm"].as_i64(), neck["short_nm"].as_i64()) {
            let need = neck["needed_nm"].as_i64().map_or(width + 2 * i64::from(sizes.clearance), |reach| 2 * reach);
            let gap = (need - 2 * short).max(0);
            d.need_um = Some((need + 999) / 1000);
            d.gap_um = Some(gap / 1000);
            let other = neck["blocker_net"].as_str().and_then(|name| board.find_net_by_name(name));
            classes = Some(json!({"clearance_nm": (need-width).max(0)/2, "net_class":spec.class_name(connection.net), "blocker_class":other.map(|n|spec.class_name(n))}));
        }
    }
    fix_for(&mut d, board, plan, index, at, item, entry, explicit_width);
    if d.kind == FailureKind::PlaneSplit
        && d.blocker.is_none()
        && let Some(layer) = layer
    {
        let reference = plan.map.reference(layer, at);
        if reference > 0 {
            d.identify(format!("reference plane {}", board.net_name(reference)));
        }
    }
    if reason.is_empty() || reason == "no path" {
        entry["reason"] = json!("The search found no route within its limits.");
    }
    if let Some(reason) = entry["reason"].as_str().filter(|reason| reason.chars().count() > 160) {
        entry["reason"] = json!(reason.chars().take(159).collect::<String>() + "…");
    }
    if let Some(classes) = classes {
        entry["clearance"] = classes;
    }
    entry["from"] = entry["at"].clone();
    if let Value::Object(fields) = json!(d) {
        entry.as_object_mut().unwrap().extend(fields);
    }
}
