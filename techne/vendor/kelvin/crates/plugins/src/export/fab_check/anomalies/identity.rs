use std::collections::BTreeSet;

use kelvin_engine::gerber::FileFunction;

use super::{Flags, ReadFile};

const SHOWN_ENTRIES: usize = 4;
const SHOWN_CHARS: usize = 120;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Copper,
    Mask,
    Silk,
    Paste,
    Outline,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Front,
    Back,
    Inner,
}

#[derive(Clone, Copy)]
struct Identity {
    kind: Kind,
    side: Option<Side>,
    position: Option<usize>,
}

struct Named {
    identity: Identity,
    evidence: String,
}

struct Declared {
    identity: Identity,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Conflict {
    Function,
    Side,
    Position,
}

struct Found<'a> {
    file: &'a str,
    named: Named,
    declared: Declared,
    conflict: Conflict,
}

pub(in super::super) struct Mismatch {
    pub(in super::super) check: &'static str,
    pub(in super::super) detail: String,
    pub(in super::super) files: Vec<String>,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Copper => "copper",
            Kind::Mask => "solder mask",
            Kind::Silk => "silkscreen",
            Kind::Paste => "paste",
            Kind::Outline => "outline",
        }
    }
}

impl Side {
    fn label(self) -> &'static str {
        match self {
            Side::Front => "front",
            Side::Back => "back",
            Side::Inner => "inner",
        }
    }
}

impl Identity {
    fn label(&self) -> String {
        self.side.map_or_else(|| self.kind.label().to_owned(), |side| format!("{} {}", side.label(), self.kind.label()))
    }
}

fn shown(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn side_word(word: &str) -> Option<Side> {
    match word {
        "top" | "front" => Some(Side::Front),
        "bottom" | "bot" | "back" => Some(Side::Back),
        _ => None,
    }
}

fn kind_word(word: &str) -> Option<Kind> {
    match word {
        "copper" | "cu" => Some(Kind::Copper),
        "mask" | "soldermask" => Some(Kind::Mask),
        "silk" | "silks" | "silkscreen" | "legend" => Some(Kind::Silk),
        "paste" | "solderpaste" | "pastemask" => Some(Kind::Paste),
        "edgecuts" | "boardoutline" => Some(Kind::Outline),
        _ => None,
    }
}

fn protel(extension: &str) -> Option<(Kind, Side)> {
    match extension {
        "gtl" => Some((Kind::Copper, Side::Front)),
        "gbl" => Some((Kind::Copper, Side::Back)),
        "gts" => Some((Kind::Mask, Side::Front)),
        "gbs" => Some((Kind::Mask, Side::Back)),
        "gto" => Some((Kind::Silk, Side::Front)),
        "gbo" => Some((Kind::Silk, Side::Back)),
        "gtp" => Some((Kind::Paste, Side::Front)),
        "gbp" => Some((Kind::Paste, Side::Back)),
        _ => None,
    }
}

fn kicad_tail(stem: &str, copper_count: usize) -> Option<Named> {
    let tail = stem.rsplit('-').next().filter(|tail| !tail.is_empty())?;
    let (kind, side, position) = match tail.to_ascii_lowercase().as_str() {
        "f_cu" => (Kind::Copper, Some(Side::Front), Some(1)),
        "b_cu" => (Kind::Copper, Some(Side::Back), Some(copper_count)),
        "f_mask" => (Kind::Mask, Some(Side::Front), None),
        "b_mask" => (Kind::Mask, Some(Side::Back), None),
        "f_silkscreen" | "f_silks" => (Kind::Silk, Some(Side::Front), None),
        "b_silkscreen" | "b_silks" => (Kind::Silk, Some(Side::Back), None),
        "f_paste" => (Kind::Paste, Some(Side::Front), None),
        "b_paste" => (Kind::Paste, Some(Side::Back), None),
        "edge_cuts" => (Kind::Outline, None, None),
        inner => {
            let number: usize = inner.strip_prefix("in")?.strip_suffix("_cu")?.parse().ok().filter(|number| (1..=62).contains(number))?;
            (Kind::Copper, Some(Side::Inner), Some(number + 1))
        }
    };
    Some(Named { identity: Identity { kind, side, position }, evidence: tail.to_owned() })
}

enum Word {
    Side(Side),
    Kind(Kind),
    Both(Kind, Side),
    Plain,
}

fn classify(word: &str) -> Word {
    if let Some(side) = side_word(word) {
        return Word::Side(side);
    }
    if let Some(kind) = kind_word(word) {
        return Word::Kind(kind);
    }
    for prefix in ["bottom", "front", "back", "top", "bot"] {
        if let (Some(rest), Some(side)) = (word.strip_prefix(prefix), side_word(prefix)) {
            let rest = rest.strip_suffix("layer").unwrap_or(rest);
            if rest.is_empty() {
                return Word::Both(Kind::Copper, side);
            }
            if let Some(kind) = kind_word(rest) {
                return Word::Both(kind, side);
            }
        }
    }
    Word::Plain
}

fn token_identity(stem: &str) -> Option<Named> {
    let lowered = stem.to_ascii_lowercase();
    let words: Vec<&str> = lowered.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let mut tokens: Vec<&str> = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let merged = words.get(index + 1).and_then(|next| match (words[index], *next) {
            ("solder", "mask") => Some("soldermask"),
            ("solder", "paste") => Some("solderpaste"),
            ("silk", "screen") => Some("silkscreen"),
            ("paste", "mask") => Some("paste"),
            ("edge", "cuts") => Some("edgecuts"),
            _ => None,
        });
        tokens.push(merged.unwrap_or(words[index]));
        index += if merged.is_some() { 2 } else { 1 };
    }
    let classes: Vec<Word> = tokens.iter().map(|token| classify(token)).collect();
    let mut sides = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for class in &classes {
        match class {
            Word::Side(side) => sides.insert(*side),
            Word::Kind(kind) => kinds.insert(*kind),
            Word::Both(kind, side) => sides.insert(*side) | kinds.insert(*kind),
            Word::Plain => false,
        };
    }
    let (Some(&side), Some(&kind)) = (sides.iter().next().filter(|_| sides.len() == 1), kinds.iter().next().filter(|_| kinds.len() == 1)) else {
        return None;
    };
    let evidence = classes.iter().position(|class| matches!(class, Word::Both(..))).map(|at| tokens[at].to_owned()).or_else(|| {
        classes.windows(2).enumerate().find_map(|(at, pair)| {
            matches!(pair, [Word::Side(_), Word::Kind(_)] | [Word::Kind(_), Word::Side(_)]).then(|| format!("{}_{}", tokens[at], tokens[at + 1]))
        })
    })?;
    Some(Named { identity: Identity { kind, side: Some(side), position: None }, evidence })
}

fn named(name: &str, copper_count: usize) -> Option<Named> {
    let file = name.rsplit('/').next().unwrap_or(name);
    let (stem, extension) = file.rsplit_once('.').unwrap_or((file, ""));
    let extension = extension.to_ascii_lowercase();
    let from_extension = protel(&extension).map(|(kind, side)| Named { identity: Identity { kind, side: Some(side), position: None }, evidence: format!(".{extension}") });
    let from_name = kicad_tail(stem, copper_count).or_else(|| token_identity(stem));
    match (from_extension, from_name) {
        (Some(by_extension), Some(by_name)) => (by_extension.identity.kind == by_name.identity.kind && by_extension.identity.side == by_name.identity.side)
            .then(|| Named { identity: by_name.identity, evidence: format!("{}, {}", by_extension.evidence, by_name.evidence) }),
        (one, other) => one.or(other),
    }
}

fn declared_side(text: &str) -> Option<Side> {
    let lowered = text.to_ascii_lowercase();
    match lowered.as_str() {
        "top" | "front" => Some(Side::Front),
        "bot" | "bottom" => Some(Side::Back),
        "inr" | "inner" => Some(Side::Inner),
        other if other.starts_with("f.") => Some(Side::Front),
        other if other.starts_with("b.") => Some(Side::Back),
        _ => None,
    }
}

fn declared(function: &FileFunction) -> Option<Declared> {
    let kind = match function.file_type().to_ascii_lowercase().as_str() {
        "copper" => Kind::Copper,
        "soldermask" => Kind::Mask,
        "legend" => Kind::Silk,
        "paste" | "solderpaste" => Kind::Paste,
        "profile" => Kind::Outline,
        _ => return None,
    };
    let side = if kind == Kind::Outline { None } else { declared_side(function.brd_layer_side()) };
    let position = if kind == Kind::Copper { function.layer_id().strip_prefix(['L', 'l']).and_then(|number| number.parse().ok()) } else { None };
    Some(Declared { identity: Identity { kind, side, position }, text: shown(&function.identity(), 60) })
}

fn conflict_of(named: &Identity, declared: &Identity) -> Option<Conflict> {
    if named.kind != declared.kind {
        return Some(Conflict::Function);
    }
    if let (Some(by_name), Some(by_function)) = (named.side, declared.side)
        && by_name != by_function
    {
        return Some(Conflict::Side);
    }
    if let (Some(by_name), Some(by_function)) = (named.position, declared.position)
        && by_name != by_function
    {
        return Some(Conflict::Position);
    }
    None
}

fn entry(found: &Found) -> String {
    format!("{} is named for the {} ({}), its file function says {}", shown(found.file, SHOWN_CHARS), found.named.identity.label(), found.named.evidence, found.declared.text)
}

fn key(found: &Found) -> (Kind, usize, usize) {
    match found.conflict {
        Conflict::Position => (found.named.identity.kind, found.named.identity.position.unwrap_or(0), found.declared.identity.position.unwrap_or(0)),
        _ => (found.named.identity.kind, found.named.identity.side.map_or(0, |side| side as usize), found.declared.identity.side.map_or(0, |side| side as usize)),
    }
}

fn mismatch(check: &'static str, lead: &str, found: &[&Found]) -> Option<Mismatch> {
    if found.is_empty() {
        return None;
    }
    let mut taken = vec![false; found.len()];
    let mut entries = Vec::new();
    for at in 0..found.len() {
        if taken[at] {
            continue;
        }
        taken[at] = true;
        let (kind, from, to) = key(found[at]);
        let partner = (check != "file_function_differs").then(|| (at + 1..found.len()).find(|&other| !taken[other] && key(found[other]) == (kind, to, from))).flatten();
        entries.push(match partner {
            Some(other) => {
                taken[other] = true;
                format!("swapped: {}; {}", entry(found[at]), entry(found[other]))
            }
            None => entry(found[at]),
        });
    }
    let more = entries.len().saturating_sub(SHOWN_ENTRIES);
    entries.truncate(SHOWN_ENTRIES);
    if more > 0 {
        entries.push(format!("and {more} more"));
    }
    Some(Mismatch { check, detail: format!("{lead}: {}", entries.join("; ")), files: found.iter().map(|found| found.file.to_owned()).collect() })
}

pub(in super::super) fn identity_mismatches(reads: &[ReadFile], flags: &Flags, copper_count: usize) -> Vec<Mismatch> {
    let mut all = Vec::new();
    for read in reads.iter().filter(|read| read.kind == "gerber" && !read.skipped) {
        let Some(declared) = read.image.as_ref().and_then(|image| image.file_function.as_ref()).and_then(declared) else { continue };
        let Some(named) = named(&read.name, copper_count) else { continue };
        let Some(conflict) = conflict_of(&named.identity, &declared.identity) else { continue };
        let known = flags.get(&read.name).is_some_and(|checks| checks.contains("copper_side_differs") || checks.contains("copper_layer_unexpected"));
        if conflict != Conflict::Function && known {
            continue;
        }
        all.push(Found { file: &read.name, named, declared, conflict });
    }
    let of = |wanted: Conflict| all.iter().filter(|found| found.conflict == wanted).collect::<Vec<_>>();
    [
        mismatch("file_function_differs", "the file function contradicts the file name", &of(Conflict::Function)),
        mismatch("layer_side_differs", "the front or back declared contradicts the file name", &of(Conflict::Side)),
        mismatch("copper_position_differs", "the copper layer number declared contradicts the file name", &of(Conflict::Position)),
    ]
    .into_iter()
    .flatten()
    .collect()
}
