use super::{BaseFills, Entry, Job, Plan, RouterInputs, Spec, settle};
use crate::core::pcb_route_limits::{CopperIds, replaced, written};
use crate::core::pcb_route_verify::{PLACEMENT, SIZES, board_with, is_clean, window::Window};
use crate::geom::{V2, box2::Box2I, seg::Seg};
use crate::kiid::Kiid;
use crate::pcb::board::Board;
use crate::pcb::layer::PcbLayerId;
use crate::pcb::track::{BoardTrack, Track};
use crate::router::pns_kicad_iface::BoardChange;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

mod acute;
pub(in crate::core) mod keepouts;
mod margin;
mod small_parts;
mod straighten;
mod vias;

const CROWDING_NOISE_NM: i64 = 50_000;

struct Edit {
    tee: Option<(Kiid, V2)>,
    pass: &'static str,
    remove: BTreeSet<Kiid>,
    tracks: Vec<Track>,
    via: Option<crate::pcb::track::Via>,
}

fn chains<'a>(board: &Board, tracks: &[&'a Track], net: i32) -> Vec<(Vec<&'a Track>, Vec<V2>)> {
    let key = |at: V2| (at.x, at.y);
    if tracks.is_empty() {
        return Vec::new();
    }
    let mut fixed: BTreeSet<_> = board
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .filter(|p| p.net == net)
        .map(|p| key(p.pos))
        .collect();
    let mut degree = BTreeMap::<_, usize>::new();
    for item in board.tracks.iter().filter(|item| item.net() == net) {
        match item {
            BoardTrack::Via(v) => {
                fixed.insert(key(v.pos));
            }
            BoardTrack::Track(t) => {
                for p in [t.start, t.end] {
                    *degree.entry(key(p)).or_default() += 1;
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut runs = Vec::new();
    for &seed in tracks {
        if !seen.insert(seed.uuid) {
            continue;
        }
        let mut run = vec![seed];
        let mut points = vec![seed.start, seed.end];
        for _ in 0..2 {
            loop {
                let end = *points.last().unwrap();
                if fixed.contains(&key(end)) || degree.get(&key(end)) != Some(&2) {
                    break;
                }
                let Some(&next) = tracks
                    .iter()
                    .find(|t| t.layer == seed.layer && t.width == seed.width && (t.start == end || t.end == end) && !seen.contains(&t.uuid))
                else {
                    break;
                };
                seen.insert(next.uuid);
                run.push(next);
                points.push(if next.start == end { next.end } else { next.start });
            }
            points.reverse();
            run.reverse();
        }
        if points.first() != points.last() {
            runs.push((run, points));
        }
    }
    runs
}

fn edit(pass: &'static str, run: &[&Track], path: &[V2], layer: PcbLayerId) -> Edit {
    Edit {
        tee: None,
        pass,
        via: None,
        remove: run.iter().map(|t| t.uuid).collect(),
        tracks: path
            .windows(2)
            .map(|p| Track {
                start: p[0],
                end: p[1],
                layer,
                ..run[0].clone()
            })
            .collect(),
    }
}

struct Manufacturing<'a> {
    spec: &'a mut Spec,
    gaps: Option<margin::Gaps>,
    asymmetric: BTreeSet<(String, i32)>,
    keepouts: &'a keepouts::Keepouts,
    courtyards: straighten::Courtyards,
}

fn proposals(mfg: &mut Manufacturing, board: &Board, entry: &Entry, net: i32, pass: &str, held: &BTreeSet<Kiid>) -> Vec<Edit> {
    let mut tracks = Vec::new();
    let mut vias = Vec::new();
    for change in &entry.changes {
        let BoardChange::Add { item, group: None } = change else { continue };
        if held.contains(&item.uuid()) || item.net() != net {
            continue;
        }
        match item {
            BoardTrack::Track(t) if !t.locked && t.mid.is_none() => tracks.push(t),
            BoardTrack::Via(v) if !v.locked && !v.is_free => vias.push(v),
            _ => {}
        }
    }
    let mut edits = Vec::new();
    if pass == "keepouts" {
        return vias.into_iter().flat_map(|v| keepouts::sites(board, mfg.keepouts, v, &tracks)).collect();
    }
    if pass == "small_parts" {
        return tracks
            .into_iter()
            .filter_map(|t| small_parts::narrow(board, t, mfg.spec, &mut mfg.asymmetric))
            .collect();
    }
    if pass == "vias" && vias.len() < 2 {
        return edits;
    }
    let mut shifts = Vec::new();
    for (run, points) in chains(board, &tracks, net) {
        let layer = run[0].layer;
        match pass {
            "margin" => {
                for (i, &track) in run.iter().enumerate() {
                    if i == 0 || i + 1 == run.len() {
                        continue;
                    }
                    let minimum = mfg.spec.sizes(net, layer, track.start).clearance;
                    let gaps = mfg.gaps.get_or_insert_with(|| margin::Gaps::new(board));
                    let Some((gap, delta)) = gaps.shift(track, minimum) else { continue };
                    let old = &points[i - 1..=i + 2];
                    let Some(p) = margin::moved(old, delta) else { continue };
                    let nearest = |path: &[V2], at: V2| path.windows(2).map(|s| Seg::new(s[0], s[1]).squared_distance(at)).min().unwrap_or(i64::MAX);
                    let approaches_pad = board.footprints.iter().flat_map(|f| &f.pads).any(|pad| {
                        if pad.net != net || !pad.is_on_layer(layer) || pad.pos == p[0] || pad.pos == p[3] {
                            return false;
                        }
                        let radius = i64::from(pad.bounding_radius(board.design.max_error)) + i64::from(track.width / 2 + minimum);
                        let distance = nearest(&p, pad.pos);
                        distance < radius * radius && distance < nearest(old, pad.pos)
                    });
                    if approaches_pad {
                        continue;
                    }
                    shifts.push(((gap, track.start.x, track.start.y), edit("margin", &run[i - 1..=i + 1], &p, layer)));
                }
            }
            "straighten" => {
                for p in straighten::candidates(&mfg.courtyards, net, &points) {
                    edits.push(edit("straighten", &run, &p, layer));
                }
            }
            "acute" => {
                if let Some(p) = acute::bevel(&points).or_else(|| acute::centre_entry(board, run[0], &points)) {
                    edits.push(edit("acute", &run, &p, layer));
                }
            }
            "vias" => {
                if let Some(to) = vias::bridge(&run, &vias, &points, &tracks) {
                    let mut change = edit("vias", &run, &points, to);
                    change
                        .remove
                        .extend(vias.iter().filter(|v| v.pos == points[0] || Some(&v.pos) == points.last()).map(|v| v.uuid));
                    if change.remove.len() == run.len() + 2 {
                        edits.push(change);
                    }
                }
            }
            _ => {}
        }
    }
    if pass == "acute" {
        edits.extend(acute::branches(board, &tracks));
    }
    shifts.sort_by_key(|(key, _)| *key);
    edits.extend(shifts.into_iter().map(|(_, e)| e));
    edits
}

fn trial(board: &Board, inputs: &RouterInputs, edit: &Edit, entry: &Entry, ids: &mut CopperIds, job: &Job) -> Result<Entry, String> {
    let mut after = board.clone();
    let mut changed = entry.clone();
    after.tracks.retain(|t| !edit.remove.contains(&t.uuid()));
    changed.changes.retain(|c| written(c).is_none_or(|t| !edit.remove.contains(&t.uuid())));
    let mut area = Box2I::default();
    let mut added = BTreeSet::new();
    if let Some(via) = &edit.via {
        let mut item = BoardTrack::Via(via.clone());
        ids.assign(&mut item);
        added.insert(item.uuid());
        area.merge_point(via.pos);
        after.tracks.push(item.clone());
        changed.changes.push(BoardChange::Add { item, group: None });
    }
    for track in &edit.tracks {
        let seg = Seg::new(track.start, track.end);
        if after.zones.iter().any(|z| {
            z.net != track.net
                && z.is_filled
                && z.fills.contains_key(&track.layer)
                && z.fill_poly_set(track.layer).collide_seg(&seg, track.width / 2, None, None)
        }) {
            return Err("foreign zone fill".into());
        }
        if after.tracks.iter().any(|item| {
            let BoardTrack::Track(t) = item else { return false };
            t.net == track.net
                && track.layer == t.layer
                && seg
                    .intersect(&Seg::new(t.start, t.end), true, false)
                    .is_some_and(|at| edit.tee != Some((t.uuid, at)) || at != track.start || (t.end - t.start).dot(track.end - track.start) != 0)
        }) {
            return Err("same-net crossing".into());
        }
        area.merge_point(track.start);
        area.merge_point(track.end);
        let mut item = BoardTrack::Track(track.clone());
        ids.assign(&mut item);
        added.insert(item.uuid());
        after.tracks.push(item.clone());
        changed.changes.push(BoardChange::Add { item, group: None });
    }
    if matches!(edit.pass, "margin" | "keepouts" | "straighten" | "acute")
        && after
            .tracks
            .iter()
            .any(|t| matches!(t, BoardTrack::Track(t) if added.contains(&t.uuid) && acute::sharp_joint(&after,t)))
    {
        return Err("acute junction".into());
    }
    let codes: Vec<_> = PLACEMENT.into_iter().chain(SIZES).collect();
    let result = Window::for_edit(&after, inputs, Some(&added))?.check_edit(area, &codes, job)?;
    if let Some(v) = result.iter().find(|v| v.items.iter().any(|id| added.contains(id))) {
        return Err(v.code.title().to_string());
    }
    Ok(changed)
}

fn adds_courtyard_crossing(courtyards: &straighten::Courtyards, edit: &Edit, net: i32, removed: &[&Track]) -> bool {
    matches!(edit.pass, "straighten" | "margin")
        && courtyards.across(net, edit.tracks.iter().map(|t| Seg::new(t.start, t.end)))
            > courtyards.across(net, removed.iter().map(|t| Seg::new(t.start, t.end)))
}

fn transitions(plan: &Plan, track: &Track) -> usize {
    let delta = track.end - track.start;
    let steps = i64::from(delta.euclidean_norm() / 100_000 + 1);
    let mut last = plan.map.reference(track.layer, track.start);
    let mut count = 0;
    for i in 1..=steps {
        let at = track.start + V2::new((i64::from(delta.x) * i / steps) as i32, (i64::from(delta.y) * i / steps) as i32);
        let next = plan.map.reference(track.layer, at);
        count += usize::from(next != last);
        last = next;
    }
    count
}

fn crowds_more(plan: &Plan, board: &Board, net: i32, edit: &Edit, old: &[&Track]) -> bool {
    let (Some(intent), Some(first)) = (&plan.intent, edit.tracks.first()) else { return false };
    let Some(guard) = intent.guard(net, first.width, || board.tracks.iter()) else { return false };
    let removed: i64 = old.iter().map(|track| guard.crowded_nm(track)).sum();
    edit.tracks.iter().map(|t| guard.crowded_nm(t)).sum::<i64>() > removed + CROWDING_NOISE_NM
}

pub(super) fn run(plan: &Plan, base: &Board, inputs: &RouterInputs, log: &mut Vec<Entry>, spec: &mut Spec, fills: &mut BaseFills, job: &Job) -> (bool, Value) {
    let mut work = log.clone();
    let held = log.iter().flat_map(|e| &e.changes).filter_map(replaced).collect();
    let mut ids = CopperIds::new(base, log.iter().flat_map(|e| &e.changes));
    let mut board = board_with(base, log);
    fills.use_verified_fill(&mut board);
    let mut order = Vec::new();
    let mut skipped = BTreeSet::new();
    for (slot, entry) in log.iter().enumerate() {
        let [index] = entry.of[..] else { continue };
        let connection = &plan.connections[index];
        let net = connection.net;
        if spec.net(net).is_some_and(|n| n.skew.is_some() || !n.length.is_empty()) {
            skipped.insert(net);
            continue;
        }
        if !spec.net(net).is_some_and(|n| n.partner.is_some())
            && !super::planes::is_drop(connection)
            && !plan.net_intent(net).is_some_and(|i| i.protect || i.pair_mate.is_some() || i.vias() > 1)
        {
            order.push((net, slot));
        }
    }
    order.sort_unstable();
    let nets = order.iter().map(|&(net, _)| net).collect::<BTreeSet<_>>();
    let project = inputs.project_file();
    let minimum = crate::pcb::design_settings::BoardDesignSettings::load(project, base).min_clearance;
    let clearance = if minimum > 0 {
        minimum
    } else {
        crate::pcb::net_settings::NetSettings::load(project, &base.legacy)
            .default_net_class
            .clearance
            .get()
    };
    let before = (!nets.is_empty()).then(|| margin::Gaps::new(&board));
    let median_before = before.as_ref().and_then(|g| g.median(&board, &nets, clearance));
    let mut mfg = Manufacturing {
        spec,
        gaps: before,
        asymmetric: BTreeSet::new(),
        keepouts: &plan.keepouts,
        courtyards: straighten::Courtyards::new(&board),
    };
    let mut tried = BTreeMap::<_, usize>::new();
    let mut applied = BTreeMap::<_, usize>::new();
    let mut undone = Vec::new();
    let mut accepted = Vec::new();
    for (net, slot) in order {
        if job.cancelled() {
            return (false, Value::Null);
        }
        let name = base.net_name(net);
        for pass in ["straighten", "acute", "vias", "margin", "small_parts", "keepouts"] {
            let mut used = BTreeSet::new();
            for candidate in proposals(&mut mfg, &board, &work[slot], net, pass, &held) {
                if job.cancelled() {
                    return (false, Value::Null);
                }
                if !candidate.remove.is_disjoint(&used) || candidate.tee.is_some_and(|(id, _)| used.contains(&id)) {
                    continue;
                }
                *tried.entry(candidate.pass).or_default() += 1;
                let removed: Vec<&Track> = board
                    .tracks
                    .iter()
                    .filter_map(|t| match t {
                        BoardTrack::Track(t) if candidate.remove.contains(&t.uuid) => Some(t),
                        _ => None,
                    })
                    .collect();
                let old = removed.iter().map(|t| transitions(plan, t)).sum::<usize>();
                let result = if candidate.tracks.iter().map(|t| transitions(plan, t)).sum::<usize>() > old {
                    Err("additional plane crossing".to_string())
                } else if adds_courtyard_crossing(&mfg.courtyards, &candidate, net, &removed) {
                    Err("additional courtyard crossing".to_string())
                } else if crowds_more(plan, &board, net, &candidate, &removed) {
                    Err("closer to an analog or clock net".to_string())
                } else {
                    trial(&board, inputs, &candidate, &work[slot], &mut ids, job)
                };
                match result {
                    Ok(entry) => {
                        used.extend(candidate.remove);
                        used.extend(candidate.tee.map(|(id, _)| id));
                        work[slot] = entry;
                        board.tracks = board_with(base, &work).tracks;
                        mfg.gaps = None;
                        *applied.entry(pass).or_default() += 1;
                        accepted.push((net, pass));
                    }
                    Err(why) => undone.push(json!({"net":name,"pass":pass,"why":why})),
                }
            }
        }
    }
    let mut kept = false;
    if !accepted.is_empty() && !job.cancelled() {
        if is_clean(plan, base, inputs, &work, fills, job) {
            let check = settle(plan, base, inputs, &mut work, &mut BTreeMap::new(), job);
            if check.unjoined == 0 && check.dangling_removed == 0 && !job.cancelled() {
                *log = work;
                kept = true;
            }
        }
        if !kept {
            applied.clear();
            for (net, pass) in accepted {
                undone.push(json!({"net":base.net_name(net),"pass":pass,"why":"final board verification"}));
            }
        }
    }
    let median_after = if kept {
        mfg.gaps.get_or_insert_with(|| margin::Gaps::new(&board)).median(&board, &nets, clearance)
    } else {
        median_before
    };
    let margin = json!({
        "tried":tried.get("margin").copied().unwrap_or_default(),
        "applied":applied.get("margin").copied().unwrap_or_default(),
        "undone":undone.iter().filter(|entry| entry["pass"]=="margin").count(),
        "median_before":median_before,
        "median_after":median_after
    });
    let asymmetry: Vec<_> = mfg
        .asymmetric
        .into_iter()
        .map(|(part, net)| json!({"part":part,"net":base.net_name(net)}))
        .collect();
    let silk: Vec<_> = log
        .iter()
        .flat_map(|e| &e.changes)
        .filter_map(written)
        .filter_map(|t| match t {
            BoardTrack::Via(v) if matches!(plan.keepouts.extra(v.pos), 6 | 14) => Some(json!({"at":[v.pos.x,v.pos.y],"net":base.net_name(v.net)})),
            _ => None,
        })
        .collect();
    (
        kept,
        json!({"margin":margin,"pour_asymmetry":asymmetry,"via_on_silk":silk,"tried":tried,"applied":applied,"undone":undone,"skipped_length":skipped.len()}),
    )
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod manufacturing_tests;
