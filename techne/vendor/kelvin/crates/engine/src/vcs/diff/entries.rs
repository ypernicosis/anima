use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::geom::box2::Box2I;
use crate::pcb::sort::str_num_cmp;

use super::{degrees, joined, millimetres, Category, Change, Entry, ItemKind, Motion, Status};

const CLUSTER_GAP_MM: f64 = 2.0;
const HEADLINE_PROPERTIES: usize = 2;

pub(super) fn group(changes: &[Change], iu_per_mm: f64) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut routing: BTreeMap<(usize, &str), Vec<usize>> = BTreeMap::new();
    let mut drawings: BTreeMap<(usize, &str), Vec<usize>> = BTreeMap::new();
    let mut setup = Vec::new();
    let mut teardrops = Vec::new();
    for (at, change) in changes.iter().enumerate() {
        match change.kind {
            ItemKind::Segment | ItemKind::Arc | ItemKind::Via => routing.entry((change.sheet, change.net.as_str())).or_default().push(at),
            ItemKind::Wire | ItemKind::Bus | ItemKind::BusEntry | ItemKind::Junction | ItemKind::NoConnect => routing.entry((change.sheet, "")).or_default().push(at),
            ItemKind::Graphic | ItemKind::Point => drawings.entry((change.sheet, change.layer.as_str())).or_default().push(at),
            ItemKind::Setup => setup.push(at),
            ItemKind::Teardrop => teardrops.push(at),
            _ => entries.push(single(changes, at, iu_per_mm)),
        }
    }
    let gap = (CLUSTER_GAP_MM * iu_per_mm).round() as i32;
    for ((sheet, net), members) in routing {
        for cluster in clusters(changes, &members, gap) {
            entries.push(routed(changes, cluster, sheet, net, iu_per_mm));
        }
    }
    for ((sheet, layer), members) in drawings {
        for cluster in clusters(changes, &members, gap) {
            entries.push(drawn(changes, cluster, sheet, layer, iu_per_mm));
        }
    }
    if !teardrops.is_empty() {
        let words: Vec<String> = teardrops.iter().map(|&at| format!("{} {}", changes[at].before.len() + changes[at].after.len(), changes[at].status.word())).collect();
        entries.push(Entry {
            status: shared_status(changes, &teardrops),
            category: Category::Zone,
            name: "Teardrops".into(),
            headline: format!("{}, redrawn from the copper around them", words.join(", ")),
            details: Vec::new(),
            changes: teardrops,
            sheet: 0,
            area: None,
        });
    }
    if !setup.is_empty() {
        let details: Vec<String> = setup.iter().flat_map(|&at| changes[at].properties.iter().map(|p| p.sentence())).collect();
        entries.push(Entry {
            status: Status::Changed,
            category: Category::Setup,
            name: "Board setup".into(),
            headline: summarised(&details),
            details,
            changes: setup,
            sheet: 0,
            area: None,
        });
    }
    entries.sort_by(order);
    entries
}

fn order(a: &Entry, b: &Entry) -> Ordering {
    (a.category, a.status, a.sheet)
        .cmp(&(b.category, b.status, b.sheet))
        .then_with(|| str_num_cmp(&a.name, &b.name).cmp(&0))
        .then_with(|| a.area.map(|area| (area.top(), area.left())).cmp(&b.area.map(|area| (area.top(), area.left()))))
        .then_with(|| a.changes.cmp(&b.changes))
}

fn summarised(sentences: &[String]) -> String {
    match sentences.len() {
        0 => String::new(),
        n if n <= HEADLINE_PROPERTIES => sentences.join(", "),
        n => format!("{}, and {} more", sentences[..HEADLINE_PROPERTIES].join(", "), n - HEADLINE_PROPERTIES),
    }
}

pub(super) fn motion_words(motion: &Motion, iu_per_mm: f64) -> String {
    let mut words = Vec::new();
    let by = motion.by();
    let distance = f64::from(by.x).hypot(f64::from(by.y));
    if distance > 0.0 {
        words.push(format!("moved {}", millimetres(distance, iu_per_mm)));
    }
    if motion.flipped {
        words.push("flipped".into());
    }
    if motion.turn != 0.0 {
        words.push(format!("rotated {}", degrees(motion.turn)));
    }
    if words.is_empty() { "moved".into() } else { words.join(", ") }
}

fn renamed(changes: &[Change], at: usize, old: &str) -> Entry {
    let change = &changes[at];
    let others: Vec<String> = change.properties.iter().filter(|p| p.after != old).map(|p| p.sentence()).collect();
    let mut said = vec![if change.description.is_empty() { "renamed".to_string() } else { format!("renamed \u{b7} {}", change.description) }];
    said.extend(others.iter().cloned());
    Entry { status: change.status, category: Category::Rename, name: format!("{old} \u{2192} {}", change.name), headline: said.join("; "), details: others, changes: vec![at], sheet: change.sheet, area: change.area() }
}

fn single(changes: &[Change], at: usize, iu_per_mm: f64) -> Entry {
    let change = &changes[at];
    if let Some(old) = change.renamed_from() {
        return renamed(changes, at, old);
    }
    let sentences: Vec<String> = change.properties.iter().filter(|p| !(change.motion.is_some_and(|m| m.flipped) && p.name == "side")).map(|p| p.sentence()).collect();
    let headline = match (change.status, &change.motion) {
        _ if change.kind == ItemKind::Net && !sentences.is_empty() => sentences.join(", "),
        (Status::Added, _) => join_words("added", &change.description),
        (Status::Removed, _) => join_words("removed", &change.description),
        (_, Some(motion)) => {
            let mut words = motion_words(motion, iu_per_mm);
            if motion.flipped
                && let Some(side) = change.properties.iter().find(|p| p.name == "side")
            {
                words = words.replace("flipped", &format!("flipped to {}", side.after));
            }
            if sentences.is_empty() { words } else { format!("{words}; {}", summarised(&sentences)) }
        }
        _ => summarised(&sentences),
    };
    let mut details = sentences;
    if !change.layer.is_empty() && !matches!(change.kind, ItemKind::Footprint | ItemKind::Symbol) {
        details.push(format!("on {}", change.layer));
    }
    let name = match change.kind {
        ItemKind::Zone => format!("Zone {}", change.name),
        ItemKind::Sheet => format!("Sheet {}", change.name),
        ItemKind::Label => format!("Label {}", change.name),
        _ => change.name.clone(),
    };
    let headline = if matches!(change.kind, ItemKind::Zone | ItemKind::Text | ItemKind::Dimension) && !change.layer.is_empty() { format!("{headline} on {}", change.layer) } else { headline };
    Entry { status: change.status, category: change.kind.category(), name, headline, details, changes: vec![at], sheet: change.sheet, area: change.area() }
}

pub(super) fn disambiguate(entries: &mut [Entry], locate: impl Fn(&Entry) -> Option<String>) {
    let mut seen: BTreeMap<(Category, usize, String), Vec<usize>> = BTreeMap::new();
    for (at, entry) in entries.iter().enumerate() {
        seen.entry((entry.category, entry.sheet, entry.name.clone())).or_default().push(at);
    }
    for members in seen.into_values().filter(|members| members.len() > 1) {
        let places: Vec<Option<String>> = members.iter().map(|&at| locate(&entries[at])).collect();
        for (order, &at) in members.iter().enumerate() {
            let alone = places[order].as_ref().filter(|place| places.iter().filter(|other| other.as_ref() == Some(*place)).count() == 1);
            entries[at].name = match alone {
                Some(place) => format!("{} near {place}", entries[at].name),
                None => format!("{} #{}", entries[at].name, order + 1),
            };
        }
    }
}

fn join_words(verb: &str, what: &str) -> String {
    if what.is_empty() { verb.to_string() } else { format!("{verb} \u{b7} {what}") }
}

fn clusters(changes: &[Change], members: &[usize], gap: i32) -> Vec<Vec<usize>> {
    let boxes: Vec<Option<Box2I>> = members.iter().map(|&at| changes[at].area().map(|area| area.inflated_by(gap / 2))).collect();
    let mut parent: Vec<usize> = (0..members.len()).collect();
    fn root(parent: &mut [usize], mut at: usize) -> usize {
        while parent[at] != at {
            parent[at] = parent[parent[at]];
            at = parent[at];
        }
        at
    }
    let mut sorted: Vec<usize> = (0..members.len()).filter(|&i| boxes[i].is_some()).collect();
    sorted.sort_by_key(|&i| boxes[i].map(|b| b.left()));
    let mut open: Vec<usize> = Vec::new();
    for &i in &sorted {
        let here = boxes[i].expect("sorted boxes exist");
        open.retain(|&j| boxes[j].expect("open boxes exist").right() >= here.left());
        for &j in &open {
            if boxes[j].expect("open boxes exist").intersects(&here) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            }
        }
        open.push(i);
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..members.len() {
        let key = root(&mut parent, i);
        groups.entry(key).or_default().push(members[i]);
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().collect();
    out.sort_by_key(|group| group[0]);
    out
}

fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else if noun.ends_with('x') || noun.ends_with('s') { "es" } else { "s" })
}

fn shared_status(changes: &[Change], members: &[usize]) -> Status {
    let first = changes[members[0]].status;
    if members.iter().all(|&at| changes[at].status == first) { first } else { Status::Changed }
}

fn tally(changes: &[Change], members: &[usize]) -> Vec<String> {
    let mut words = Vec::new();
    for status in Status::ALL {
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for &at in members {
            if changes[at].status == status {
                *kinds.entry(changes[at].kind.noun()).or_default() += 1;
            }
        }
        if kinds.is_empty() {
            continue;
        }
        let list: Vec<String> = kinds.iter().map(|(noun, &count)| plural(count, noun)).collect();
        words.push(format!("{} {}", list.join(" and "), status.word()));
    }
    words
}

fn layers_of(changes: &[Change], members: &[usize]) -> Vec<String> {
    let mut layers: Vec<String> = members.iter().map(|&at| changes[at].layer.clone()).filter(|layer| !layer.is_empty()).collect();
    layers.sort();
    layers.dedup();
    layers
}

fn area_of(changes: &[Change], members: &[usize]) -> Option<Box2I> {
    members.iter().fold(None, |area, &at| joined(area, changes[at].area()))
}

fn routed(changes: &[Change], members: Vec<usize>, sheet: usize, net: &str, iu_per_mm: f64) -> Entry {
    let status = shared_status(changes, &members);
    let layers = layers_of(changes, &members);
    let schematic = members.iter().any(|&at| matches!(changes[at].kind, ItemKind::Wire | ItemKind::Bus | ItemKind::BusEntry | ItemKind::Junction | ItemKind::NoConnect));
    let mut words = tally(changes, &members);
    if status == Status::Moved
        && let Some(motion) = changes[members[0]].motion
        && members.iter().all(|&at| changes[at].motion.map(|m| m.by()) == Some(motion.by()))
    {
        words = vec![format!("{} {}", plural(members.len(), "item"), motion_words(&motion, iu_per_mm))];
    }
    let name = if schematic { "Wiring".to_string() } else if net.is_empty() { "Unconnected copper".to_string() } else { net.to_string() };
    let mut headline = words.join(", ");
    if !schematic && !layers.is_empty() {
        let shown = layers.iter().filter(|layer| !layer.contains('\u{2013}')).cloned().collect::<Vec<_>>();
        if !shown.is_empty() {
            headline = format!("{headline} on {}", shown.join(", "));
        }
    }
    let details = members
        .iter()
        .flat_map(|&at| {
            let change = &changes[at];
            change.properties.iter().map(move |p| format!("{}: {}", change.kind.noun(), p.sentence()))
        })
        .take(12)
        .collect();
    Entry { status, category: Category::Routing, name, headline, details, area: area_of(changes, &members), changes: members, sheet }
}

fn drawn(changes: &[Change], members: Vec<usize>, sheet: usize, layer: &str, iu_per_mm: f64) -> Entry {
    if members.len() == 1 {
        let mut entry = single(changes, members[0], iu_per_mm);
        if !layer.is_empty() && !entry.name.contains(layer) {
            entry.headline = format!("{} on {layer}", entry.headline);
        }
        return entry;
    }
    let status = shared_status(changes, &members);
    let outline = layer == "Edge.Cuts";
    let name = if outline { "Board outline".to_string() } else if layer.is_empty() { "Graphics".to_string() } else { format!("{layer} graphics") };
    Entry { status, category: Category::Drawing, name, headline: tally(changes, &members).join(", "), details: Vec::new(), area: area_of(changes, &members), changes: members, sheet }
}
