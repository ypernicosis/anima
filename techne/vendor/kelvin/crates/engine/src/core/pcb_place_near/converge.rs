use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::ax::mm;
use crate::geom::V2;
use crate::geom::box2::Box2I;
use crate::kiid::Kiid;
use crate::pcb::item_bbox::footprint_bbox;

use crate::core::args::{ArgDef, ArgKind, Args};
use crate::core::commands::CommandDef;
use crate::core::commit::Commit;
use crate::core::design::DocId;
use crate::core::pcb_place_near;
use crate::core::pcb_route_pair::named_footprint;
use crate::core::CommandError;

const ANCHORS: [&str; 5] = ["J", "P", "H", "MH", "FID"];

pub(in crate::core) const OPEN_CHANNEL: CommandDef = CommandDef {
    name: "board.open_channel",
    effects: &[],
    title: "Nudge parts out of a routing channel",
    description: "Clears a straight corridor between two points of copper that the router could not join, in one undo step: each unlocked part \
                  whose extent lies within half of width_mm of the line from from_mm to to_mm moves sideways, away from the line, by the \
                  smallest multiple of step_mm (up to max_shift_mm) at which it is out of the corridor, to the nearest free spot there (no \
                  courtyard overlap, pads clear of other nets, inside the board outline). Parts that hold an end of the line, locked parts, \
                  the parts named in lock and connectors, mounting holes and fiducials (references J, P, H, MH, FID) never move. Tracks and \
                  vias already routed to a moved part stay where they are. The output lists the parts that moved with old and new position \
                  and shift, and in left each part in the corridor that could not be moved.",
    args: &[
        ArgDef::new("from_mm", ArgKind::Json, "One end of the corridor, [x, y] in millimetres.").required(),
        ArgDef::new("to_mm", ArgKind::Json, "The other end, [x, y] in millimetres.").required(),
        ArgDef::new("width_mm", ArgKind::Number, "The width of the corridor to clear: the track width plus its clearance on both sides.").default("0.6"),
        ArgDef::new("lock", ArgKind::Texts, "References of parts that must not move."),
        ArgDef::new("max_shift_mm", ArgKind::Number, "The farthest any part moves.").default("2"),
        ArgDef::new("step_mm", ArgKind::Number, "The shifts tried: step_mm, twice step_mm, and so on up to max_shift_mm.").default("0.5"),
    ],
    kicad_actions: &[],
    run: open_channel,
};

fn corner_points(bbox: Box2I) -> [(f64, f64); 4] {
    let (l, t, r, b) = (f64::from(bbox.left()), f64::from(bbox.top()), f64::from(bbox.right()), f64::from(bbox.bottom()));
    [(l, t), (r, t), (r, b), (l, b)]
}

fn gap_to_segment(point: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = if dx == 0.0 && dy == 0.0 { 0.0 } else { (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0) };
    (point.0 - a.0 - along * dx).hypot(point.1 - a.1 - along * dy)
}

fn gap_to_box(point: (f64, f64), bbox: Box2I) -> f64 {
    let dx = (f64::from(bbox.left()) - point.0).max(point.0 - f64::from(bbox.right())).max(0.0);
    let dy = (f64::from(bbox.top()) - point.1).max(point.1 - f64::from(bbox.bottom())).max(0.0);
    dx.hypot(dy)
}

fn corridor_gap(a: V2, b: V2, bbox: Box2I) -> f64 {
    if bbox.intersects_segment(a, b) {
        return 0.0;
    }
    let (pa, pb) = ((f64::from(a.x), f64::from(a.y)), (f64::from(b.x), f64::from(b.y)));
    corner_points(bbox).iter().map(|corner| gap_to_segment(*corner, pa, pb)).chain([gap_to_box(pa, bbox), gap_to_box(pb, bbox)]).fold(f64::INFINITY, f64::min)
}

fn point_mm(arg: &str, value: &Value) -> Result<V2, CommandError> {
    let pair = value.as_array().filter(|pair| pair.len() == 2).and_then(|pair| Some((pair[0].as_f64()?, pair[1].as_f64()?)));
    let Some((x, y)) = pair.filter(|(x, y)| x.abs() < 2000.0 && y.abs() < 2000.0) else { return Err(CommandError::argument(arg, format!("expected [x, y] in millimetres, found {value}"))) };
    Ok(V2::new((x * 1e6).round() as i32, (y * 1e6).round() as i32))
}

fn length_mm(args: &Args, name: &str, default: f64) -> Result<i32, CommandError> {
    let value = args.opt_number(name).unwrap_or(default);
    if !value.is_finite() || value <= 0.0 || value > 1000.0 {
        return Err(CommandError::argument(name, format!("{value} is not a length in millimetres above 0")));
    }
    Ok((value * 1e6).round() as i32)
}

fn open_channel(commit: &mut Commit, args: &Args) -> Result<(), CommandError> {
    let (a, b) = (point_mm("from_mm", args.json("from_mm"))?, point_mm("to_mm", args.json("to_mm"))?);
    let half = f64::from(length_mm(args, "width_mm", 0.6)?) / 2.0;
    let (max_shift, step) = (length_mm(args, "max_shift_mm", 2.0)?, length_mm(args, "step_mm", 0.5)?);
    let board = commit.design().pcb();
    let mut fixed: BTreeSet<Kiid> = BTreeSet::new();
    for name in args.opt_texts("lock").unwrap_or_default() {
        fixed.insert(named_footprint(board, "lock", name)?.uuid);
    }
    let mut candidates: Vec<(String, Kiid)> = Vec::new();
    let mut pinned: Vec<(String, &'static str)> = Vec::new();
    for part in board.footprints.iter() {
        let holds_end = part.pads.iter().any(|pad| (pad.pos - a).euclidean_norm() < 500_000 || (pad.pos - b).euclidean_norm() < 500_000);
        if holds_end || footprint_bbox(board, part, false).is_none_or(|bbox| corridor_gap(a, b, bbox) >= half) {
            continue;
        }
        let prefix: String = part.reference().chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_ascii_uppercase();
        if part.locked {
            pinned.push((part.reference().to_string(), "it is locked"));
        } else if fixed.contains(&part.uuid) {
            pinned.push((part.reference().to_string(), "it is in lock"));
        } else if ANCHORS.contains(&prefix.as_str()) {
            pinned.push((part.reference().to_string(), "connectors, mounting holes and fiducials stay"));
        } else {
            candidates.push((part.reference().to_string(), part.uuid));
        }
    }
    candidates.sort();
    pinned.sort();
    let mut moved = Vec::new();
    let mut left: Vec<Value> = pinned
        .iter()
        .map(|(reference, why)| json!({ "what": format!("{reference} in the corridor"), "why": why, "fix": "unlock it or move it by hand" }))
        .collect();
    for (reference, id) in candidates {
        let board = commit.design().pcb();
        let part = board.footprints.iter().find(|part| part.uuid == id).expect("the candidate is on the board");
        let Some(bbox) = footprint_bbox(board, part, false) else { continue };
        if corridor_gap(a, b, bbox) >= half {
            continue;
        }
        let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
        let length = dx.hypot(dy).max(1.0);
        let centre = bbox.center();
        let side = if dx * f64::from(centre.y - a.y) - dy * f64::from(centre.x - a.x) < 0.0 { -1.0 } else { 1.0 };
        let (nx, ny) = (-dy / length * side, dx / length * side);
        let from = part.pos;
        let mut landed = None;
        for shift in (1..).map(|k| k * step).take_while(|shift| *shift <= max_shift) {
            let ideal = V2::new(centre.x + (nx * f64::from(shift)).round() as i32, centre.y + (ny * f64::from(shift)).round() as i32);
            let Ok(found) = pcb_place_near::spot(commit.design(), commit.project(), id, &pcb_place_near::point_target(ideal)) else { continue };
            let mut shifted = bbox;
            shifted.move_by(found.by);
            if corridor_gap(a, b, shifted) >= half && i64::from(found.by.euclidean_norm()) <= i64::from(max_shift) + i64::from(step) {
                landed = Some(found.by);
                break;
            }
        }
        match landed {
            Some(by) => {
                commit.modify(DocId::Board, id, |slot| slot.move_by(by))?;
                let to = from + by;
                moved.push(json!({ "ref": reference, "from_mm": [mm(i64::from(from.x)), mm(i64::from(from.y))], "to_mm": [mm(i64::from(to.x)), mm(i64::from(to.y))], "shift_mm": mm(i64::from(by.euclidean_norm())) }));
            }
            None => left.push(json!({ "what": format!("{reference} in the corridor"), "why": format!("no free spot within {} mm takes it out of the corridor", mm(i64::from(max_shift))), "at": [mm(i64::from(from.x)), mm(i64::from(from.y))], "fix": "lock it and widen max_shift_mm, or move it by hand" })),
        }
    }
    let mut output = json!({ "moved": moved, "clear": left.is_empty() });
    if !left.is_empty() {
        output["left"] = json!(left);
    }
    commit.output(output);
    Ok(())
}
