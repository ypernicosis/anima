// Port of KiCad 10.0.8 common/drawing_sheet/drawing_sheet_parser.cpp.

use std::borrow::Cow;
use std::fmt;

use super::base64;
use super::{
    Color, CornerAnchor, DS_MAX_REPEAT_COUNT, DrawingSheet, DsBitmap, DsItem, DsItemKind, DsPolygons, DsText, HAlign, PageOption,
    PointCoord, SEXPR_WORKSHEET_FILE_VERSION, VAlign, Xy,
};
use crate::sexpr::{self, Atom, List, Node};

const OVERBAR_FIX_VERSION: i64 = 20210606;

const BARE_KEYWORDS: &[&str] = &[
    "generator", "generator_version", "setup", "line", "rect", "polygon", "bitmap", "tbtext", "linewidth", "textsize", "textlinewidth", "left_margin",
    "right_margin", "top_margin", "bottom_margin", "comment", "name", "option", "repeat", "incrx", "incry", "start", "end", "pos", "rotate", "pts", "xy",
    "scale", "data", "pngdata", "incrlabel", "maxlen", "maxheight", "font", "justify", "face", "size", "color",
];

fn with_implied_parentheses(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut previous = 0u8;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                previous = b'"';
                at += 1;
            }
            b'(' | b')' => {
                previous = byte;
                at += 1;
            }
            _ if byte.is_ascii_whitespace() => at += 1,
            _ => {
                let end = bytes[at..].iter().position(|b| b.is_ascii_whitespace() || matches!(*b, b'(' | b')' | b'"')).map_or(bytes.len(), |n| at + n);
                if previous == b')' && BARE_KEYWORDS.contains(&&text[at..end]) {
                    let buffer = out.get_or_insert_with(String::new);
                    buffer.push_str(&text[copied..at]);
                    buffer.push('(');
                    copied = at;
                }
                previous = bytes[end - 1];
                at = end;
            }
        }
    }
    match out {
        Some(mut buffer) => {
            buffer.push_str(&text[copied..]);
            Cow::Owned(buffer)
        }
        None => Cow::Borrowed(text),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DrawingSheetError {
    pub offset: usize,
    pub message: String,
}

impl fmt::Display for DrawingSheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.offset)
    }
}

impl std::error::Error for DrawingSheetError {}

type Result<T> = std::result::Result<T, DrawingSheetError>;

fn error<T>(offset: usize, message: impl Into<String>) -> Result<T> {
    Err(DrawingSheetError { offset, message: message.into() })
}

fn unexpected<T>(list: &List<'_>) -> Result<T> {
    error(list.span.start, format!("unexpected '{}'", list.name()))
}

impl DrawingSheet {
    pub fn parse(text: &str) -> Result<DrawingSheet> {
        let mut sheet = DrawingSheet::default();
        sheet.file_format_version_at_load = sheet.read_into(text)?;
        Ok(sheet)
    }

    pub fn append(&mut self, text: &str) -> Result<()> {
        self.read_into(text).map(|_| ())
    }

    fn read_into(&mut self, text: &str) -> Result<i64> {
        let sheet = self;
        let mut version = 0;
        let text = with_implied_parentheses(text);
        let root = sexpr::parse(&text).map_err(|e| DrawingSheetError { offset: e.offset, message: format!("{:?}", e.kind) })?;
        let mut generator_version = String::new();
        let mut body = root.args();

        if matches!(root.name(), "kicad_wks" | "drawing_sheet") {
            let found = body.first().and_then(Node::as_list).filter(|list| list.name() == "version");
            let Some(version_list) = found else { return error(root.span.start, "expecting version") };
            version = i64::from(int_arg(version_list)?);
            body = &body[1..];
        } else if root.name() != "page_layout" {
            return error(root.span.start, format!("unexpected '{}'", root.name()));
        }

        for item in body {
            let Some(list) = item.as_list() else { return error(item.span().start, "unexpected atom") };
            match list.name() {
                "generator" => {
                    expect_atoms(list, 1)?;
                }
                "generator_version" => generator_version = text_arg(list)?,
                "setup" => {
                    if version > SEXPR_WORKSHEET_FILE_VERSION {
                        return error(
                            list.span.start,
                            format!("format version {version} from generator {generator_version} is newer than this program reads"),
                        );
                    }
                    parse_setup(list, sheet)?;
                }
                "line" => sheet.items.push(parse_graphic(list, DsItemKind::Segment)?),
                "rect" => sheet.items.push(parse_graphic(list, DsItemKind::Rect)?),
                "polygon" => sheet.items.push(parse_polygon(list)?),
                "bitmap" => sheet.items.push(parse_bitmap(list)?),
                "tbtext" => sheet.items.push(parse_text(list, version)?),
                _ => return unexpected(list),
            }
        }
        Ok(version)
    }
}

fn expect_atoms<'l, 'a>(list: &'l List<'a>, count: usize) -> Result<Vec<&'l Atom<'a>>> {
    let atoms: Vec<&Atom<'a>> = list.args().iter().filter_map(Node::as_atom).collect();
    if atoms.len() != count || list.args().len() != count {
        return error(list.span.start, format!("({}) needs {count} value(s)", list.name()));
    }
    Ok(atoms)
}

fn text_arg(list: &List<'_>) -> Result<String> {
    Ok(expect_atoms(list, 1)?[0].text().into_owned())
}

fn number(atom: &Atom<'_>) -> Result<f64> {
    match atom.f64() {
        Some(value) if !atom.quoted => Ok(value),
        _ => error(atom.start, "expecting a number"),
    }
}

fn numbers(list: &List<'_>, count: usize) -> Result<Vec<f64>> {
    expect_atoms(list, count)?.into_iter().map(number).collect()
}

fn double_arg(list: &List<'_>) -> Result<f64> {
    Ok(numbers(list, 1)?[0])
}

fn int_arg(list: &List<'_>) -> Result<i32> {
    let atom = expect_atoms(list, 1)?[0];
    number(atom)?;
    let digits = atom.raw.trim_start_matches(['+', '-']);
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let value: i64 = digits[..end].parse().unwrap_or(0);
    let signed = if atom.raw.starts_with('-') { -value } else { value };
    Ok(signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

fn repeat_arg(list: &List<'_>) -> Result<i32> {
    Ok(int_arg(list)?.clamp(1, DS_MAX_REPEAT_COUNT))
}

fn parse_coordinate(list: &List<'_>) -> Result<PointCoord> {
    let args = list.args();
    let coordinate_number = |index: usize| match args.get(index).and_then(Node::as_atom) {
        Some(atom) => number(atom),
        None => error(list.span.start, "a coordinate needs x and y"),
    };
    let mut coordinate = PointCoord { pos: Xy { x: coordinate_number(0)?, y: coordinate_number(1)? }, anchor: CornerAnchor::RbCorner };
    for node in &args[2..] {
        coordinate.anchor = match node.as_atom().map(|atom| atom.raw) {
            Some("ltcorner") => CornerAnchor::LtCorner,
            Some("lbcorner") => CornerAnchor::LbCorner,
            Some("rbcorner") => CornerAnchor::RbCorner,
            Some("rtcorner") => CornerAnchor::RtCorner,
            _ => return error(node.span().start, "unexpected corner"),
        };
    }
    Ok(coordinate)
}

fn parse_option(list: &List<'_>, item: &mut DsItem) -> Result<()> {
    for node in list.args() {
        item.page_option = match node.as_atom().map(|atom| atom.raw) {
            Some("page1only") => PageOption::FirstPageOnly,
            Some("notonpage1") => PageOption::SubsequentPages,
            _ => return error(node.span().start, "unexpected option"),
        };
    }
    Ok(())
}

fn parse_setup(list: &List<'_>, sheet: &mut DrawingSheet) -> Result<()> {
    for node in list.args() {
        let Some(entry) = node.as_list() else { return error(node.span().start, "unexpected atom") };
        match entry.name() {
            "linewidth" => sheet.default_line_width = double_arg(entry)?,
            "textsize" => {
                let size = numbers(entry, 2)?;
                sheet.default_text_size = Xy { x: size[0], y: size[1] };
            }
            "textlinewidth" => sheet.default_text_thickness = double_arg(entry)?,
            "left_margin" => sheet.left_margin = double_arg(entry)?,
            "right_margin" => sheet.right_margin = double_arg(entry)?,
            "top_margin" => sheet.top_margin = double_arg(entry)?,
            "bottom_margin" => sheet.bottom_margin = double_arg(entry)?,
            _ => return unexpected(entry),
        }
    }
    Ok(())
}

fn parse_common(entry: &List<'_>, item: &mut DsItem) -> Result<bool> {
    match entry.name() {
        "comment" => item.info = text_arg(entry)?,
        "name" => item.name = text_arg(entry)?,
        "option" => parse_option(entry, item)?,
        "repeat" => item.repeat_count = repeat_arg(entry)?,
        "incrx" => item.increment.x = double_arg(entry)?,
        "incry" => item.increment.y = double_arg(entry)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn members<'l, 'a>(list: &'l List<'a>, skip: usize) -> Result<impl Iterator<Item = &'l List<'a>>> {
    let rest = &list.args()[skip..];
    if let Some(atom) = rest.iter().find(|node| node.as_atom().is_some()) {
        return error(atom.span().start, "unexpected atom");
    }
    Ok(rest.iter().filter_map(Node::as_list))
}

fn parse_graphic(list: &List<'_>, kind: DsItemKind) -> Result<DsItem> {
    let mut item = DsItem::new(kind);
    for entry in members(list, 0)? {
        if parse_common(entry, &mut item)? {
            continue;
        }
        match entry.name() {
            "start" => item.pos = parse_coordinate(entry)?,
            "end" => item.end = parse_coordinate(entry)?,
            "linewidth" => item.line_width = double_arg(entry)?,
            _ => return unexpected(entry),
        }
    }
    Ok(item)
}

fn parse_polygon(list: &List<'_>) -> Result<DsItem> {
    let mut polygons = DsPolygons::default();
    let mut item = DsItem::new(DsItemKind::Segment);
    for entry in members(list, 0)? {
        if parse_common(entry, &mut item)? {
            continue;
        }
        match entry.name() {
            "pos" => item.pos = parse_coordinate(entry)?,
            "rotate" => polygons.orient = double_arg(entry)?,
            "linewidth" => item.line_width = double_arg(entry)?,
            "pts" => polygons.contours.push(parse_outline(entry)?),
            _ => return unexpected(entry),
        }
    }
    item.kind = DsItemKind::Polygons(polygons);
    Ok(item)
}

fn parse_outline(list: &List<'_>) -> Result<Vec<Xy>> {
    members(list, 0)?
        .map(|corner| match corner.name() {
            "xy" => {
                let xy = numbers(corner, 2)?;
                Ok(Xy { x: xy[0], y: xy[1] })
            }
            _ => unexpected(corner),
        })
        .collect()
}

fn parse_bitmap(list: &List<'_>) -> Result<DsItem> {
    let mut bitmap = DsBitmap { scale: 1.0, image: Vec::new(), from_pngdata: false };
    let mut item = DsItem::new(DsItemKind::Segment);
    for entry in members(list, 0)? {
        if parse_common(entry, &mut item)? {
            continue;
        }
        match entry.name() {
            "pos" => item.pos = parse_coordinate(entry)?,
            "linewidth" => item.line_width = double_arg(entry)?,
            "scale" => bitmap.scale = double_arg(entry)?,
            "data" => {
                let encoded: String = entry.args().iter().filter_map(Node::as_atom).map(|atom| atom.raw).collect();
                bitmap.image = base64::decode(&encoded).ok_or(DrawingSheetError { offset: entry.span.start, message: "invalid image data".into() })?;
            }
            "pngdata" => {
                bitmap.image = parse_pngdata(entry)?;
                bitmap.from_pngdata = true;
            }
            _ => return unexpected(entry),
        }
    }
    item.kind = DsItemKind::Bitmap(bitmap);
    Ok(item)
}

fn parse_pngdata(list: &List<'_>) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for entry in members(list, 0)? {
        if entry.name() != "data" {
            return unexpected(entry);
        }
        let Some(line) = entry.args().first().and_then(Node::as_atom) else { return error(entry.span.start, "expecting a symbol or a number") };
        let line = line.raw.as_bytes();
        let mut at = 0;
        while at < line.len() {
            let digits: Vec<u8> = line[at..].iter().copied().skip_while(u8::is_ascii_whitespace).take_while(u8::is_ascii_hexdigit).collect();
            if digits.is_empty() {
                break;
            }
            let value = digits.iter().fold(0u32, |value, digit| value.wrapping_mul(16).wrapping_add((*digit as char).to_digit(16).unwrap_or(0)));
            bytes.push(value as u8);
            at += 3;
        }
    }
    Ok(bytes)
}

fn parse_text(list: &List<'_>, version: i64) -> Result<DsItem> {
    let Some(first) = list.args().first().and_then(Node::as_atom) else { return error(list.span.start, "expecting text") };
    let mut base = convert_legacy_variable_refs(&first.text());
    if version < OVERBAR_FIX_VERSION {
        base = convert_to_new_overbar_notation(&base);
    }
    let mut text = DsText::new(base);
    let mut item = DsItem::new(DsItemKind::Segment);
    for entry in members(list, 1)? {
        if parse_common(entry, &mut item)? {
            continue;
        }
        match entry.name() {
            "pos" => item.pos = parse_coordinate(entry)?,
            "incrlabel" => item.increment_label = int_arg(entry)?,
            "maxlen" => text.bounding_box_size.x = double_arg(entry)?,
            "maxheight" => text.bounding_box_size.y = double_arg(entry)?,
            "font" => parse_font(entry, &mut text, &mut item)?,
            "justify" => parse_justify(entry, &mut text)?,
            "rotate" => text.orient = double_arg(entry)?,
            _ => return unexpected(entry),
        }
    }
    item.kind = DsItemKind::Text(text);
    Ok(item)
}

fn parse_font(list: &List<'_>, text: &mut DsText, item: &mut DsItem) -> Result<()> {
    text.color = None;
    for node in list.args() {
        match node {
            Node::Atom(atom) => match atom.raw {
                "bold" => text.bold = true,
                "italic" => text.italic = true,
                other => return error(atom.start, format!("unexpected '{other}'")),
            },
            Node::List(entry) => match entry.name() {
                "face" => text.font_face = text_arg(entry)?,
                "size" => {
                    let size = numbers(entry, 2)?;
                    text.size = Xy { x: size[0], y: size[1] };
                }
                "linewidth" => item.line_width = double_arg(entry)?,
                "color" => {
                    let values = numbers(entry, 4)?;
                    let channel = |value: f64| (value as i64).clamp(0, 255) as u8;
                    let color = Color { r: channel(values[0]), g: channel(values[1]), b: channel(values[2]), a: values[3].clamp(0.0, 1.0) };
                    text.color = (color != Color { r: 0, g: 0, b: 0, a: 0.0 }).then_some(color);
                }
                _ => return unexpected(entry),
            },
        }
    }
    Ok(())
}

fn parse_justify(list: &List<'_>, text: &mut DsText) -> Result<()> {
    for node in list.args() {
        match node.as_atom().map(|atom| atom.raw) {
            Some("center") => (text.h_justify, text.v_justify) = (HAlign::Center, VAlign::Center),
            Some("left") => text.h_justify = HAlign::Left,
            Some("right") => text.h_justify = HAlign::Right,
            Some("top") => text.v_justify = VAlign::Top,
            Some("bottom") => text.v_justify = VAlign::Bottom,
            _ => return error(node.span().start, "unexpected justification"),
        }
    }
    Ok(())
}

fn convert_legacy_variable_refs(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let Some(format) = chars.next() else { break };
        match format {
            '%' => out.push('%'),
            'D' => out.push_str("${ISSUE_DATE}"),
            'R' => out.push_str("${REVISION}"),
            'K' => out.push_str("${KICAD_VERSION}"),
            'Z' => out.push_str("${PAPER}"),
            'S' => out.push_str("${#}"),
            'N' => out.push_str("${##}"),
            'F' => out.push_str("${FILENAME}"),
            'L' => out.push_str("${LAYER}"),
            'P' => out.push_str("${SHEETPATH}"),
            'Y' => out.push_str("${COMPANY}"),
            'T' => out.push_str("${TITLE}"),
            'C' => {
                if let Some(digit @ '0'..='8') = chars.next() {
                    out.push_str(&format!("${{COMMENT{}}}", digit as u8 - b'0' + 1));
                }
            }
            _ => {}
        }
    }
    out
}

fn convert_to_new_overbar_notation(old: &str) -> String {
    if old == "~" {
        return old.to_string();
    }
    let chars: Vec<char> = old.chars().collect();
    let mut out = String::with_capacity(old.len());
    let mut in_overbar = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '~' {
            match (chars.get(i + 1), chars.get(i + 2)) {
                (Some('~'), Some('{')) => {
                    out.push_str("~~{}");
                    i += 1;
                    continue;
                }
                (Some('~'), _) => {
                    out.push('~');
                    i += 2;
                    continue;
                }
                (Some('{'), _) => return old.to_string(),
                _ => {
                    if in_overbar {
                        out.push('}');
                    } else {
                        out.push_str("~{");
                    }
                    in_overbar = !in_overbar;
                    i += 1;
                    continue;
                }
            }
        } else if matches!(c, ' ' | '}' | ')') && in_overbar {
            out.push('}');
            in_overbar = false;
        }
        out.push(c);
        i += 1;
    }
    if in_overbar {
        out.push('}');
    }
    out
}
