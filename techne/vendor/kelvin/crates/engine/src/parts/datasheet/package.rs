use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::text::{Cell, Line, Page};

static COUNTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,3})X\s*\(\s*(\d*\.?\d+)\s*\)?").expect("the pattern is valid"));
static LONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(\s*(\d*\.?\d+)\s*\)$").expect("the pattern is valid"));
static BRACKET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[\s*(\d*\.?\d+)\s*(?:-\s*(\d*\.?\d+)\s*)?\]").expect("the pattern is valid"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d*\.\d+|\d+)(\s*(BSC|REF))?$").expect("the pattern is valid"));
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{1,4}\d{4}[A-Z]$").expect("the pattern is valid"));

const BELOW: f64 = 17.0;
const ASIDE: f64 = 45.0;
const CONSISTENT: f64 = 0.06;
const BODY_BEYOND_PINS: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Soic,
    Sot,
}

impl Family {
    pub fn of(label: &str) -> Option<Family> {
        let flat = flat(label);
        if flat.contains("SOT89") || flat.contains("TSOT") {
            None
        } else if flat.contains("SOT") {
            Some(Family::Sot)
        } else if flat.contains("SOIC") || flat == "SO8" || flat == "SO14" || flat == "SO16" || flat.starts_with("SOP") {
            Some(Family::Soic)
        } else {
            None
        }
    }

    fn named(self, title: &str) -> bool {
        let flat = flat(title);
        match self {
            Family::Soic => flat.contains("SOIC") || flat.contains("SMALLOUTLINEINTEGRATED") || flat.contains("SO8"),
            Family::Sot => flat.contains("SOT"),
        }
    }
}

pub fn flat(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pattern {
    pub pitch: f64,
    pub spacing: f64,
    pub pad_length: f64,
    pub pad_width: f64,
    pub page: usize,
    pub from: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub width: f64,
    pub length: f64,
    pub page: Option<usize>,
}

pub struct Wanted<'a> {
    pub family: Family,
    pub label: &'a str,
    pub pins: usize,
}

impl Wanted<'_> {
    fn mentioned(&self, page: &Page) -> bool {
        let flat = flat(&page.text());
        self.label.split(',').map(str::trim).filter(|part| Family::of(part) == Some(self.family)).any(|part| {
            let part = self::flat(part);
            part.len() >= 3 && flat.contains(&part)
        })
    }

    fn titled(&self, page: &Page) -> bool {
        let head: Vec<String> = page.lines.iter().take(14).map(Line::text).collect();
        let head = head.join(" ");
        self.family.named(&head) && flat(&head).contains(&format!("{}LEAD", self.pins))
    }
}

fn holds(page: &Page, words: &str) -> bool {
    let wanted = flat(words);
    page.lines.iter().any(|line| flat(&line.text()).contains(&wanted))
}

fn value(text: &str) -> Option<f64> {
    NUMBER.captures(text.trim()).and_then(|found| found[1].parse().ok())
}

fn bracket(page: &Page, at: usize, cell: &Cell) -> Option<(f64, f64)> {
    let y = page.lines[at].y;
    let read = |text: &str| BRACKET.captures(text.trim()).and_then(|found| {
        let low: f64 = found[1].parse().ok()?;
        let high = found.get(2).and_then(|high| high.as_str().parse().ok()).unwrap_or(low);
        Some((low, high))
    });
    page.lines[at..]
        .iter()
        .take_while(|line| line.y - y <= BELOW)
        .skip(1)
        .flat_map(|line| &line.cells)
        .filter(|below| (below.centre() - cell.centre()).abs() <= ASIDE)
        .filter_map(|below| read(&below.text).map(|found| ((below.centre() - cell.centre()).abs(), found)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|found| found.1)
}

fn drawing_code(page: &Page) -> Option<String> {
    page.lines.iter().take(6).flat_map(|line| &line.cells).map(|cell| cell.text.trim()).find(|text| CODE.is_match(text)).map(str::to_string)
}

fn drawn(page: &Page, wanted: &Wanted) -> Option<Pattern> {
    let title: Vec<String> = page.lines.iter().take(4).map(Line::text).collect();
    if !holds(page, "EXAMPLE BOARD LAYOUT") || !wanted.family.named(&title.join(" ")) {
        return None;
    }
    let mut counted: Vec<(usize, f64)> = Vec::new();
    let mut lone: Vec<f64> = Vec::new();
    for (at, line) in page.lines.iter().enumerate() {
        for cell in &line.cells {
            let text = cell.text.trim();
            let millimetres = |written: &str| bracket(page, at, cell).map(|found| found.0).or_else(|| written.parse().ok());
            if let Some(found) = COUNTED.captures(text) {
                if let (Ok(count), Some(size)) = (found[1].parse(), millimetres(&found[2])) {
                    counted.push((count, size));
                }
            } else if let Some(found) = LONE.captures(text)
                && let Some(size) = millimetres(&found[1])
            {
                lone.push(size);
            }
        }
    }
    let mut pads: Vec<f64> = counted.iter().filter(|(count, _)| *count == wanted.pins).map(|(_, size)| *size).collect();
    pads.sort_by(f64::total_cmp);
    let (width, length) = (*pads.first()?, *pads.last()?);
    if pads.len() < 2 {
        return None;
    }
    let pitch = counted.iter().filter(|(count, _)| *count < wanted.pins).map(|(_, size)| *size).min_by(f64::total_cmp)?;
    let spacing = lone.into_iter().filter(|size| *size > length).max_by(f64::total_cmp)?;
    Some(Pattern { pitch, spacing, pad_length: length, pad_width: width, page: page.number, from: "the example board layout drawing" })
}

fn labelled(page: &Page, wanted: &Wanted) -> Option<Pattern> {
    if !holds(page, "RECOMMENDED LAND PATTERN") || !wanted.titled(page) {
        return None;
    }
    let row = |label: &str| {
        let line = page.lines.iter().find(|line| line.cells.first().is_some_and(|cell| cell.text.starts_with(label)))?;
        line.cells.iter().skip(1).rev().find_map(|cell| value(&cell.text))
    };
    Some(Pattern {
        pitch: row("Contact Pitch")?,
        spacing: row("Contact Pad Spacing")?,
        pad_width: row("Contact Pad Width")?,
        pad_length: row("Contact Pad Length")?,
        page: page.number,
        from: "the recommended land pattern table",
    })
}

fn lettered(page: &Page, wanted: &Wanted) -> Option<Pattern> {
    let start = page.lines.iter().position(|line| flat(&line.text()).contains("SUGGESTEDPADLAYOUT"))?;
    if !wanted.mentioned(page) {
        return None;
    }
    let mut values: BTreeMap<String, f64> = BTreeMap::new();
    for line in &page.lines[start..] {
        if let [symbol, size] = line.cells.as_slice()
            && symbol.text.len() <= 3
            && symbol.text.starts_with(['C', 'G', 'X', 'Y', 'Z'])
            && let Some(size) = value(&size.text)
        {
            values.entry(symbol.text.clone()).or_insert(size);
        }
    }
    let get = |name: &str| values.get(name).copied();
    let (width, length) = (get("X")?, get("Y")?);
    let (spacing, pitch) = match (get("C1"), get("C2"), get("C")) {
        (Some(first), Some(second), _) => {
            let outer = get("Z")?;
            if (first + length - outer).abs() <= CONSISTENT {
                (first, second)
            } else if (second + length - outer).abs() <= CONSISTENT {
                (second, first)
            } else {
                return None;
            }
        }
        (_, _, Some(pitch)) => {
            let outer = if get("X1").is_some() { get("Y1")? } else { get("Z")? };
            (outer - length, pitch)
        }
        _ => return None,
    };
    Some(Pattern { pitch, spacing, pad_length: length, pad_width: width, page: page.number, from: "the suggested pad layout table" })
}

pub fn pattern(pages: &[Page], wanted: &Wanted) -> Option<Pattern> {
    let found = pages.iter().find_map(|page| drawn(page, wanted).or_else(|| labelled(page, wanted)).or_else(|| lettered(page, wanted)))?;
    let sound = [found.pitch, found.spacing, found.pad_length, found.pad_width].iter().all(|size| size.is_finite() && *size > 0.05 && *size < 60.0);
    (sound && found.pad_width < found.pitch && found.spacing > found.pad_length).then_some(found)
}

fn noted(page: &Page, note: &str) -> Option<f64> {
    page.lines.iter().enumerate().find_map(|(at, line)| {
        line.cells.iter().filter(|cell| cell.text.trim() == note).find_map(|under| {
            page.lines[..at]
                .iter()
                .rev()
                .take_while(|above| line.y - above.y <= BELOW)
                .flat_map(|above| &above.cells)
                .filter(|above| (above.left - under.left).abs() <= ASIDE / 2.0)
                .find_map(|above| BRACKET.captures(above.text.trim()).and_then(|found| Some((found[1].parse::<f64>().ok()? + found.get(2)?.as_str().parse::<f64>().ok()?) / 2.0)))
        })
    })
}

fn toleranced(page: &Page, label: &str) -> Option<f64> {
    let line = page.lines.iter().find(|line| line.cells.first().is_some_and(|cell| cell.text.starts_with(label)))?;
    let values: Vec<f64> = line.cells.iter().skip(1).flat_map(|cell| cell.text.split_whitespace()).filter_map(value).collect();
    match values.as_slice() {
        [only] => Some(*only),
        [low, high] => Some((low + high) / 2.0),
        [_, nominal, _] => Some(*nominal),
        _ => None,
    }
}

fn symbols(page: &Page, symbol: &str) -> Option<f64> {
    let line = page.lines.iter().find(|line| line.cells.first().is_some_and(|cell| cell.text.trim() == symbol))?;
    let values: Vec<f64> = line.cells.iter().skip(1).flat_map(|cell| cell.text.split_whitespace()).filter_map(value).collect();
    match values.as_slice() {
        [low, high, ..] => Some((low + high) / 2.0),
        [only] => Some(*only),
        [] => None,
    }
}

pub fn body(pages: &[Page], wanted: &Wanted, pattern: &Pattern) -> Body {
    let code = pages.iter().find(|page| page.number == pattern.page).and_then(drawing_code);
    let stated = pages.iter().find_map(|page| {
        let read = if let Some(code) = code.as_ref().filter(|_| holds(page, "PACKAGE OUTLINE")) {
            (drawing_code(page).as_ref() == Some(code)).then(|| Some((noted(page, "NOTE 4")?, noted(page, "NOTE 3")?))).flatten()
        } else if holds(page, "Dimension Limits") && wanted.titled(page) {
            toleranced(page, "Molded Package Width").zip(toleranced(page, "Overall Length"))
        } else if holds(page, "Package Outline Dimensions") && wanted.mentioned(page) {
            symbols(page, "E1").zip(symbols(page, "D"))
        } else {
            None
        };
        read.filter(|(width, length)| *width > 0.3 && *length > 0.3 && *width < 40.0 && *length < 60.0).map(|(width, length)| Body { width, length, page: Some(page.number) })
    });
    stated.unwrap_or_else(|| {
        let along = match wanted.family {
            Family::Soic => wanted.pins / 2,
            Family::Sot => 3,
        };
        let round = |size: f64| (size * 100.0).round() / 100.0;
        Body { width: round(pattern.spacing - pattern.pad_length), length: round((along.max(1) - 1) as f64 * pattern.pitch + BODY_BEYOND_PINS), page: None }
    })
}
