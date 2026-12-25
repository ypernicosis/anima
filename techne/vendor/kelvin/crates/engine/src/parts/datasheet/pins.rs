use std::sync::LazyLock;

use regex::Regex;

use super::text::{Cell, Line, Page};

static NUMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,4}(\s*,\s*\d{1,4})*\s*,?$").expect("the pattern is valid"));
static VARIANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,4}\s*\([A-Za-z0-9]+\)$").expect("the pattern is valid"));
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[~!]?[\{]?[A-Za-z][A-Za-z0-9+\-/_#\{\}\.\[\]\(\)~, ]{0,23}$").expect("the pattern is valid"));
static SECTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\.\d+(\.\d+)*$").expect("the pattern is valid"));

const HEADER_REACH: f64 = 42.0;
const MISSES: usize = 6;

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub label: String,
    pub left: f64,
    pub right: f64,
}

impl Column {
    fn centre(&self) -> f64 {
        (self.left + self.right) / 2.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub numbers: Vec<Option<Vec<u32>>>,
    pub name: String,
    pub kind: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PinTable {
    pub page: usize,
    pub packages: Vec<Column>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    Name,
    Number,
    Kind,
    Description,
    Title,
}

fn role(text: &str) -> Option<Role> {
    match text.trim().trim_end_matches(|c: char| c == ':' || c.is_ascii_digit() && text.ends_with(')')).to_ascii_lowercase().as_str() {
        "name" | "pin name" | "symbol" | "pin symbol" | "signal" | "signal name" | "mnemonic" => Some(Role::Name),
        "no." | "no" | "pin no." | "pin no" | "pin number" | "number" | "pin #" | "pin" => Some(Role::Number),
        "type" | "i/o" | "pin type" => Some(Role::Kind),
        "description" | "function" | "pin function" | "functional description" => Some(Role::Description),
        "pin description" => Some(Role::Title),
        _ => None,
    }
}

fn numbers(text: &str) -> Option<Option<Vec<u32>>> {
    let text = text.trim();
    if matches!(text, "—" | "-" | "–" | "--" | "N/A") {
        return Some(None);
    }
    if VARIANT.is_match(text) {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        return digits.parse().ok().map(|number| Some(vec![number]));
    }
    NUMBERS.is_match(text).then(|| Some(text.split(',').filter_map(|part| part.trim().parse().ok()).collect()))
}

struct Header {
    name: Cell,
    number: Cell,
    kind: Option<Cell>,
    description: Option<Cell>,
    lines: (usize, usize),
}

fn header(lines: &[Line], at: usize) -> Option<Header> {
    let name = lines[at].cells.iter().find(|cell| role(&cell.text) == Some(Role::Name))?.clone();
    let near: Vec<(usize, &Line)> = lines.iter().enumerate().filter(|(_, line)| (line.y - lines[at].y).abs() <= HEADER_REACH).collect();
    let find = |wanted: Role| near.iter().flat_map(|(index, line)| line.cells.iter().map(move |cell| (*index, cell))).filter(|(_, cell)| role(&cell.text) == Some(wanted)).min_by(|a, b| (lines[a.0].y - lines[at].y).abs().total_cmp(&(lines[b.0].y - lines[at].y).abs()));
    let number = find(Role::Number).filter(|(_, cell)| cell.text.trim().len() > 3 || near.iter().any(|(_, line)| line.cells.iter().any(|other| role(&other.text) == Some(Role::Description) || role(&other.text) == Some(Role::Kind))))?;
    let kind = find(Role::Kind);
    let description = find(Role::Description);
    let used = [Some(number.0), kind.map(|found| found.0), description.map(|found| found.0), Some(at)];
    let first = used.iter().flatten().copied().min().unwrap_or(at);
    let last = used.iter().flatten().copied().max().unwrap_or(at);
    Some(Header { name, number: number.1.clone(), kind: kind.map(|found| found.1.clone()), description: description.map(|found| found.1.clone()), lines: (first, last) })
}

fn is_data(line: &Line, header: &Header) -> bool {
    let name = named(line, header);
    name.is_some() && line.cells.iter().any(|cell| matches!(numbers(&cell.text), Some(Some(_))) && cell.right < header.description.as_ref().map_or(f64::MAX, |found| found.left))
}

fn named<'a>(line: &'a Line, header: &Header) -> Option<&'a Cell> {
    let target = header.name.centre();
    let reach = (header.name.right - header.name.left).max(40.0);
    line.cells
        .iter()
        .filter(|cell| NAME.is_match(cell.text.trim()) && role(&cell.text).is_none())
        .filter(|cell| (cell.centre() - target).abs() <= reach || (cell.left - header.name.left).abs() <= 12.0)
        .min_by(|a, b| (a.centre() - target).abs().total_cmp(&(b.centre() - target).abs()))
}

fn columns(lines: &[Line], header: &Header) -> (Vec<Column>, usize) {
    let mut end = header.lines.1;
    let mut found: Vec<Column> = Vec::new();
    let low = lines[header.lines.0].y;
    for (index, line) in lines.iter().enumerate().skip(header.lines.0) {
        if is_data(line, header) || line.y - low > 2.0 * HEADER_REACH {
            break;
        }
        end = end.max(index);
        let near_number = |cell: &&Cell| {
            let centre = cell.centre();
            role(&cell.text).is_none()
                && centre < header.description.as_ref().map_or(f64::MAX, |found| found.left)
                && header.kind.as_ref().is_none_or(|kind| (centre - kind.centre()).abs() > 14.0)
                && (centre - header.name.centre()).abs() > 18.0
                && (centre - header.number.centre()).abs() < 130.0
                && cell.text.len() <= 24
        };
        for cell in line.cells.iter().filter(near_number) {
            let label = cell.text.trim().trim_end_matches(',').to_string();
            match found.iter_mut().find(|column| cell.left < column.right + 2.0 && cell.right > column.left - 2.0) {
                Some(column) => {
                    column.label = format!("{}, {label}", column.label);
                    column.left = column.left.min(cell.left);
                    column.right = column.right.max(cell.right);
                }
                None => found.push(Column { label, left: cell.left, right: cell.right }),
            }
        }
    }
    found.sort_by(|a, b| a.left.total_cmp(&b.left));
    if found.is_empty() {
        found.push(Column { label: String::new(), left: header.number.left, right: header.number.right });
    }
    (found, end)
}

fn row(line: &Line, header: &Header, packages: &[Column]) -> Option<Row> {
    let name = named(line, header)?;
    let mut cells: Vec<Option<Vec<u32>>> = vec![None; packages.len()];
    let mut seen = false;
    for cell in &line.cells {
        if cell == name {
            continue;
        }
        let Some(value) = numbers(&cell.text) else { continue };
        let Some((at, column)) = packages.iter().enumerate().min_by(|a, b| (a.1.centre() - cell.centre()).abs().total_cmp(&(b.1.centre() - cell.centre()).abs())) else { continue };
        if (column.centre() - cell.centre()).abs() <= 34.0 {
            seen = true;
            cells[at] = value;
        }
    }
    if !seen {
        return None;
    }
    let under = |column: &Option<Cell>| {
        let column = column.as_ref()?;
        line.cells
            .iter()
            .filter(|cell| *cell != name && (cell.centre() - column.centre()).abs() <= 40.0 || (cell.left - column.left).abs() <= 60.0)
            .filter(|cell| numbers(&cell.text).is_none() && *cell != name)
            .min_by(|a, b| (a.left - column.left).abs().total_cmp(&(b.left - column.left).abs()))
            .map(|cell| cell.text.trim().to_string())
    };
    let kind = under(&header.kind).unwrap_or_default();
    let description = line.cells.iter().filter(|cell| header.description.is_some() && cell.left > name.right && numbers(&cell.text).is_none() && cell.text.trim() != kind).map(|cell| cell.text.trim()).collect::<Vec<_>>().join(" ");
    Some(Row { numbers: cells, name: name.text.trim().to_string(), kind, description })
}

fn table(page: &Page, header: Header) -> Option<PinTable> {
    let (packages, end) = columns(&page.lines, &header);
    let mut rows: Vec<Row> = Vec::new();
    let mut misses = 0;
    for line in page.lines.iter().skip(end + 1) {
        if line.cells.first().is_some_and(|cell| SECTION.is_match(cell.text.trim())) && !rows.is_empty() {
            break;
        }
        match row(line, &header, &packages) {
            Some(found) => {
                rows.push(found);
                misses = 0;
            }
            None => {
                misses += 1;
                if misses > MISSES && !rows.is_empty() {
                    break;
                }
            }
        }
    }
    (rows.len() >= 2).then_some(PinTable { page: page.number, packages, rows })
}

pub fn tables(pages: &[Page]) -> Vec<PinTable> {
    let mut found = Vec::new();
    for page in pages {
        for at in 0..page.lines.len() {
            if let Some(header) = header(&page.lines, at)
                && let Some(table) = table(page, header)
            {
                found.push(table);
                break;
            }
        }
    }
    found
}
