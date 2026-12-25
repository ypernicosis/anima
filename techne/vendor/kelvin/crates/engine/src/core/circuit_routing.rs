use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};

use crate::geom::V2;
use crate::pcb::board::Board;
use crate::pcb::footprint::Footprint;
use crate::pcb::item_bbox::pad_bbox;
use crate::pcb::track::BoardTrack;

pub(super) struct Cluster {
    pub tracks: Vec<usize>,
    pub pads: Vec<(usize, usize)>,
}

pub(super) fn track_net(track: &BoardTrack) -> i32 {
    match track {
        BoardTrack::Track(track) => track.net,
        BoardTrack::Via(via) => via.net,
    }
}

fn ends(track: &BoardTrack) -> Vec<V2> {
    match track {
        BoardTrack::Track(track) => vec![track.start, track.end],
        BoardTrack::Via(via) => vec![via.pos],
    }
}

fn on_track(point: V2, track: &BoardTrack) -> bool {
    let BoardTrack::Track(track) = track else { return false };
    if track.mid.is_some() {
        return false;
    }
    let (a, b, p) = ([f64::from(track.start.x), f64::from(track.start.y)], [f64::from(track.end.x), f64::from(track.end.y)], [f64::from(point.x), f64::from(point.y)]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0) };
    let (cx, cy) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (cx * cx + cy * cy).sqrt() <= f64::from(track.width) / 2.0
}

fn root(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}

pub(super) fn clusters(tracks: &[BoardTrack], footprints: &[&Footprint], max_error: i32) -> Vec<Cluster> {
    let mut parent: Vec<usize> = (0..tracks.len()).collect();
    let mut by_net: HashMap<i32, Vec<usize>> = HashMap::new();
    for (index, track) in tracks.iter().enumerate().filter(|(_, track)| track_net(track) > 0) {
        by_net.entry(track_net(track)).or_default().push(index);
    }
    for members in by_net.values() {
        let mut at: HashMap<V2, usize> = HashMap::new();
        for &index in members {
            for point in ends(&tracks[index]) {
                let first = *at.entry(point).or_insert(index);
                let (a, b) = (root(&mut parent, first), root(&mut parent, index));
                parent[a] = b;
            }
        }
        for &index in members {
            for point in ends(&tracks[index]) {
                for &other in members.iter().filter(|&&other| other != index && on_track(point, &tracks[other])) {
                    let (a, b) = (root(&mut parent, other), root(&mut parent, index));
                    parent[a] = b;
                }
            }
        }
    }
    let mut groups: HashMap<usize, Cluster> = HashMap::new();
    for index in (0..tracks.len()).filter(|&index| track_net(&tracks[index]) > 0) {
        let top = root(&mut parent, index);
        groups.entry(top).or_insert_with(|| Cluster { tracks: Vec::new(), pads: Vec::new() }).tracks.push(index);
    }
    let mut clusters: Vec<Cluster> = groups.into_values().collect();
    clusters.sort_by_key(|cluster| cluster.tracks[0]);
    for (footprint_index, footprint) in footprints.iter().enumerate() {
        for (pad_index, pad) in footprint.pads.iter().enumerate().filter(|(_, pad)| pad.net > 0) {
            let bbox = pad_bbox(pad, max_error);
            for cluster in clusters.iter_mut().filter(|cluster| track_net(&tracks[cluster.tracks[0]]) == pad.net) {
                if cluster.tracks.iter().any(|&index| ends(&tracks[index]).into_iter().any(|point| bbox.contains(point))) {
                    cluster.pads.push((footprint_index, pad_index));
                }
            }
        }
    }
    clusters
}

pub(super) type PinNets = BTreeMap<(String, String), (String, String)>;

pub(super) fn pin_nets(board: &Board) -> PinNets {
    let mut pins = PinNets::new();
    for footprint in board.footprints.iter().filter(|footprint| !footprint.path.is_empty()) {
        for pad in footprint.pads.iter().filter(|pad| !pad.number.is_empty()) {
            let net = usize::try_from(pad.net).ok().filter(|_| pad.net > 0).and_then(|net| board.nets.get(net)).cloned().unwrap_or_default();
            pins.insert((footprint.path.clone(), pad.number.clone()), (format!("{}-{}", footprint.reference(), pad.number), net));
        }
    }
    pins
}

fn split(pins: &[(&String, &String, &String)]) -> Vec<Vec<String>> {
    let mut groups: BTreeMap<&String, Vec<String>> = BTreeMap::new();
    let mut alone = Vec::new();
    for (pin, _, other) in pins {
        if other.is_empty() {
            alone.push(vec![(*pin).clone()]);
        } else {
            groups.entry(other).or_default().push((*pin).clone());
        }
    }
    let mut groups: Vec<Vec<String>> = groups.into_values().chain(alone).collect();
    groups.sort();
    groups
}

fn changes(pins: &[(&String, &String, &String)], change: &str) -> Vec<Value> {
    let mut by_net: BTreeMap<&String, Vec<(&String, &String, &String)>> = BTreeMap::new();
    for &(pin, net, other) in pins.iter().filter(|(_, net, _)| !net.is_empty()) {
        by_net.entry(net).or_default().push((pin, net, other));
    }
    by_net
        .into_iter()
        .filter_map(|(net, members)| {
            let groups = split(&members);
            (groups.len() > 1).then(|| json!({ "change": change, "net": net, "groups": groups }))
        })
        .collect()
}

pub(super) fn connection_changes(before: &PinNets, after: &PinNets) -> Vec<Value> {
    let kept: Vec<(&String, &String, &String)> = before.iter().filter_map(|(key, (pin, was))| after.get(key).map(|(_, now)| (pin, was, now))).collect();
    let swapped: Vec<(&String, &String, &String)> = kept.iter().map(|&(pin, was, now)| (pin, now, was)).collect();
    changes(&kept, "separated").into_iter().chain(changes(&swapped, "joined")).collect()
}

fn group_words(group: &[String]) -> String {
    match group {
        [one] => one.clone(),
        [a, b, c, rest @ ..] if !rest.is_empty() => format!("({a}, {b}, {c} and {} more)", rest.len()),
        many => format!("({})", many.join(", ")),
    }
}

pub(super) fn connection_words(changes: &[Value]) -> String {
    let sentences: Vec<String> = changes
        .iter()
        .map(|change| {
            let groups: Vec<String> = change["groups"].as_array().into_iter().flatten().map(|group| {
                let pins: Vec<String> = group.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
                group_words(&pins)
            }).collect();
            let listed = match groups.as_slice() {
                [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
                other => other.join(""),
            };
            match change["change"].as_str() {
                Some("joined") => format!("{listed} are now connected on {}", change["net"].as_str().unwrap_or_default()),
                _ => format!("{listed} are no longer connected"),
            }
        })
        .collect();
    if sentences.is_empty() { String::new() } else { format!("{}.", sentences.join("; ")) }
}
