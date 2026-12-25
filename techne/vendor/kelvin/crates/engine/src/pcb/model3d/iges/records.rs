// Port of KiCad 10.0.8 plugins/3d/oce/loadmodel.cpp (readIGES): the fixed-column IGES records that IGESControl_Reader reads.

use std::collections::HashMap;

use super::super::step::StepError;

pub struct Entry {
    pub de: usize,
    pub kind: u32,
    pub transform: usize,
    pub colour: i64,
    pub form: i64,
    pub blanked: bool,
    pub independent: bool,
    pub fields: Vec<String>,
}

impl Entry {
    pub fn real(&self, index: usize) -> Option<f64> {
        let text = self.fields.get(index)?.trim();
        text.replace(['D', 'd'], "E").parse().ok()
    }

    pub fn int(&self, index: usize) -> Option<i64> {
        let text = self.fields.get(index)?.trim();
        text.parse().ok().or_else(|| self.real(index).map(|value| value as i64))
    }

    pub fn pointer(&self, index: usize) -> usize {
        self.int(index).map_or(0, |value| value.unsigned_abs() as usize)
    }

    pub fn count(&self, index: usize) -> Option<usize> {
        self.int(index).and_then(|value| usize::try_from(value).ok())
    }
}

pub struct Iges {
    pub millimetres_per_unit: f64,
    pub entries: Vec<Entry>,
    by_de: HashMap<usize, usize>,
}

impl Iges {
    pub fn entry(&self, de: usize) -> Option<&Entry> {
        self.by_de.get(&de).map(|index| &self.entries[*index])
    }
}

const DATA_COLUMNS: usize = 72;
const PARAMETER_COLUMNS: usize = 64;

pub fn parse(text: &str) -> Result<Iges, StepError> {
    let mut global = String::new();
    let mut directory: Vec<&str> = Vec::new();
    let mut parameters: Vec<&str> = Vec::new();
    let mut starts = false;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let Some(section) = line.as_bytes().get(DATA_COLUMNS).copied() else { continue };
        if !line.is_char_boundary(DATA_COLUMNS) {
            continue;
        }
        match section {
            b'S' => starts = true,
            b'G' => global.push_str(&line[..DATA_COLUMNS]),
            b'D' => directory.push(line),
            b'P' => parameters.push(line),
            _ => {}
        }
    }
    if !starts || directory.len() < 2 || parameters.is_empty() {
        return Err(StepError::Syntax);
    }
    let delimiters = delimiters(&global);
    let global_fields = fields(&global, delimiters);
    let millimetres_per_unit = unit_millimetres(&global_fields);
    let mut entries = Vec::new();
    let mut by_de = HashMap::new();
    for (pair, lines) in directory.chunks_exact(2).enumerate() {
        let de = pair * 2 + 1;
        let (first, second) = (lines[0], lines[1]);
        let column = |line: &str, n: usize| -> Option<i64> { line.get(n * 8..n * 8 + 8)?.trim().parse().ok() };
        let Some(kind) = column(first, 0).and_then(|kind| u32::try_from(kind).ok()) else { continue };
        let first_line = column(first, 1).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        let line_count = column(second, 3).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        if first_line == 0 || line_count == 0 || first_line + line_count - 1 > parameters.len() {
            continue;
        }
        let data: String = parameters[first_line - 1..first_line - 1 + line_count].iter().map(|line| line.get(..PARAMETER_COLUMNS).unwrap_or(line)).collect();
        let mut all = fields(&data, delimiters);
        if all.is_empty() {
            continue;
        }
        all.remove(0);
        let status = first.get(64..72).unwrap_or("");
        let digit = |n: usize| status.get(n * 2..n * 2 + 2).and_then(|text| text.trim().parse::<u32>().ok()).unwrap_or(0);
        by_de.insert(de, entries.len());
        entries.push(Entry {
            de,
            kind,
            transform: column(first, 6).and_then(|n| usize::try_from(n).ok()).unwrap_or(0),
            colour: column(second, 2).unwrap_or(0),
            form: column(second, 4).unwrap_or(0),
            blanked: digit(0) == 1,
            independent: digit(1) == 0,
            fields: all,
        });
    }
    if entries.is_empty() {
        return Err(StepError::Syntax);
    }
    Ok(Iges { millimetres_per_unit, entries, by_de })
}

fn delimiters(global: &str) -> (char, char) {
    let parameter = if global.starts_with("1H") { global.chars().nth(2).unwrap_or(',') } else { ',' };
    let after_first = global.strip_prefix("1H").map_or(global, |rest| rest.get(parameter.len_utf8()..).unwrap_or(""));
    let rest = after_first.strip_prefix(parameter).unwrap_or(after_first);
    let record = rest.strip_prefix("1H").and_then(|text| text.chars().next()).unwrap_or(';');
    (parameter, record)
}

fn fields(text: &str, (parameter, record): (char, char)) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    let mut result = Vec::new();
    let mut current = String::new();
    let mut at = 0;
    while at < characters.len() {
        let c = characters[at];
        if current.is_empty() && c.is_ascii_digit() {
            let mut end = at;
            while end < characters.len() && characters[end].is_ascii_digit() {
                end += 1;
            }
            if characters.get(end) == Some(&'H') {
                let length: usize = characters[at..end].iter().collect::<String>().parse().unwrap_or(0);
                let start = end + 1;
                let stop = (start + length).min(characters.len());
                result.push(characters[start..stop].iter().collect());
                at = stop;
                if characters.get(at) == Some(&parameter) {
                    at += 1;
                } else if characters.get(at) == Some(&record) {
                    return result;
                }
                continue;
            }
        }
        if c == parameter {
            result.push(std::mem::take(&mut current));
        } else if c == record {
            result.push(std::mem::take(&mut current));
            return result;
        } else if c != ' ' || !current.is_empty() {
            current.push(c);
        }
        at += 1;
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

pub(super) fn unit_millimetres(global: &[String]) -> f64 {
    let flag: i64 = global.get(13).and_then(|text| text.trim().parse().ok()).unwrap_or(2);
    match flag {
        1 => 25.4,
        4 => 304.8,
        5 => 1_609_344.0,
        6 => 1000.0,
        7 => 1_000_000.0,
        8 => 0.0254,
        9 => 0.001,
        10 => 10.0,
        11 => 0.0000254,
        3 => match global.get(14).map(|name| name.trim().to_ascii_uppercase()).as_deref() {
            Some("IN" | "INCH") => 25.4,
            Some("FT" | "FOOT") => 304.8,
            Some("M" | "METER" | "METRE") => 1000.0,
            Some("CM") => 10.0,
            _ => 1.0,
        },
        _ => 1.0,
    }
}
