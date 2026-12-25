// Port of KiCad 10.0.8 eeschema/sch_io/kicad_legacy/sch_io_kicad_legacy_lib_cache.cpp (Load, loadDocs, loadHeader,
// LoadPart, loadAliases, loadField and loadFootprintFilters) and eeschema/sch_io/sch_io_mgr.cpp (ConvertLibrary).

pub mod helpers;
mod items;
mod plugin;
mod write;
#[cfg(test)]
mod write_tests;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use crate::font::strings::{EscapeContext, escape_string};
use crate::geom::V2;
use crate::pcb::overbar::convert_to_new_overbar_notation;
use crate::sch::common::{HAlign, VAlign, unescape_string};
use crate::sch::field::{Field, FieldId, MANDATORY_FIELDS};
use crate::sch::lib_symbol::{LibSymbol, PowerKind, SymbolLib};

use helpers::{LineReader, R, first, from_utf8, parse_char, parse_int, parse_quoted_string, parse_unquoted_string, str_compare};

use crate::ctext::is_c_space as is_space;

pub use helpers::LegacyLibError;
pub use plugin::{create_library, delete_library, delete_symbol_from_library, format_part, save_library, save_symbol_to_library};
pub use write::write_library;
pub(crate) use write::{escaped_utf8, iu_to_mils};

const LIBFILE_IDENT: &str = "EESchema-LIBRARY Version";
const DOCFILE_IDENT: &str = "EESchema-DOCLIB  Version 2.0";

pub fn lib_version(major: i32, minor: i32) -> i32 {
    major * 100 + minor
}

fn use_old_doc_file_format(major: i32, minor: i32) -> bool {
    lib_version(major, minor) <= lib_version(2, 4)
}

use crate::ctext::mils;

fn trim_end(text: &str) -> &str {
    text.trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c'])
}

fn tokens(line: &[u8]) -> Vec<String> {
    let text = String::from_utf8(line.to_vec()).unwrap_or_default();
    text.split([' ', '\t', '\r', '\n']).filter(|token| !token.is_empty()).map(str::to_string).collect()
}

struct Cached {
    symbol: LibSymbol,
    parent: Option<usize>,
}

pub struct LegacyLibCache {
    symbols: Vec<Cached>,
    map: BTreeMap<String, usize>,
    path: PathBuf,
    modified: bool,
}

impl LegacyLibCache {
    pub fn load(path: &Path) -> R<LegacyLibCache> {
        let io_error = |message: String| LegacyLibError { message, line_number: 0, offset: 0 };
        if !path.is_file() {
            return Err(io_error(format!("Library file '{}' not found.", path.display())));
        }
        let source = fs::read(path).map_err(|error| io_error(error.to_string()))?;
        let mut reader = LineReader::new(&source);
        let Some(line) = reader.read_line() else { return Err(io_error("Unexpected end of file.".to_string())) };
        let Some(line) = str_compare(LIBFILE_IDENT, line).or_else(|| str_compare("EESchema-LIB Version", line)) else {
            return reader.error("file is not a valid symbol or symbol library file", line);
        };
        let (mut major, mut line) = parse_int(&reader, line)?;
        let minor;
        if first(line) == b'/' {
            major = 2;
            minor = 3;
        } else {
            if first(line) != b'.' {
                return reader.error("invalid file version formatting in header", line);
            }
            (minor, line) = parse_int(&reader, &line[1..])?;
        }
        if major < 1 || !(0..=99).contains(&minor) {
            return reader.error("invalid file version in header", line);
        }
        let symbol_file = str_compare("SYMBOL", line).is_some();
        let mut cache = LegacyLibCache { symbols: Vec::new(), map: BTreeMap::new(), path: path.to_path_buf(), modified: false };
        while let Some(line) = reader.read_line() {
            if first(line) == b'#' || is_space(first(line)) {
                continue;
            }
            if !symbol_file && str_compare("$HEADER", line).is_some() {
                load_header(&mut reader)?;
            }
            if str_compare("DEF", line).is_some() {
                let (symbol, aliases) = load_part(&mut reader, major, minor)?;
                let root = cache.symbols.len() + aliases.len();
                for alias in aliases {
                    cache.insert(alias, Some(root));
                }
                cache.insert(symbol, None);
            }
        }
        if use_old_doc_file_format(major, minor) {
            cache.load_docs(&path.with_extension("dcm"))?;
        }
        Ok(cache)
    }

    fn insert(&mut self, symbol: LibSymbol, parent: Option<usize>) {
        self.map.insert(symbol.name.clone(), self.symbols.len());
        self.symbols.push(Cached { symbol, parent });
    }

    fn load_docs(&mut self, path: &Path) -> R<()> {
        if !path.is_file() {
            return Ok(());
        }
        let source = fs::read(path).map_err(|error| LegacyLibError { message: error.to_string(), line_number: 0, offset: 0 })?;
        let mut reader = LineReader::new(&source);
        let Some(line) = reader.read_line() else {
            return Err(LegacyLibError { message: "symbol document library file is empty".to_string(), line_number: 0, offset: 0 });
        };
        if str_compare(DOCFILE_IDENT, line).is_none() {
            return reader.error("invalid document library file version formatting in header", line);
        }
        let mut current: Option<usize> = None;
        while let Some(line) = reader.read_line() {
            if first(line) == b'#' {
                continue;
            }
            let Some(rest) = str_compare("$CMP", line) else { return reader.error("$CMP command expected", line) };
            let alias_name = from_utf8(rest);
            if let Some(&index) = self.map.get(trim_end(&alias_name)) {
                current = Some(index);
            }
            while let Some(line) = reader.read_line() {
                if str_compare("$ENDCMP", line).is_some() {
                    break;
                }
                let text = from_utf8(line.get(2..).unwrap_or(&[]));
                let text = trim_end(&text);
                let symbol = current.map(|index| &mut self.symbols[index].symbol);
                match first(line) {
                    b'D' => {
                        if let Some(symbol) = symbol {
                            symbol.field_mut(FieldId::Description).expect("a symbol has its mandatory fields").set_text(text);
                        }
                    }
                    b'K' => {
                        if let Some(symbol) = symbol {
                            symbol.keywords = text.to_string();
                        }
                    }
                    b'F' => {
                        if let Some(symbol) = symbol {
                            symbol.field_mut(FieldId::Datasheet).expect("a symbol has its mandatory fields").set_text(text);
                        }
                    }
                    0 | b'\n' | b'\r' | b'#' => {}
                    _ => return reader.error("expected token in symbol definition", line),
                }
            }
        }
        Ok(())
    }

    pub fn symbol_lib(&self) -> SymbolLib {
        let symbols = self
            .map
            .values()
            .map(|&index| {
                let cached = &self.symbols[index];
                let mut symbol = cached.symbol.clone();
                if let Some(parent) = cached.parent {
                    symbol.is_derived = true;
                    symbol.parent_name = self.symbols[parent].symbol.name.clone();
                }
                symbol
            })
            .collect();
        SymbolLib { symbols, ..SymbolLib::default() }
    }

    pub fn convert(&self) -> SymbolLib {
        let mut symbols: Vec<LibSymbol> = Vec::new();
        let mut new_names: HashMap<usize, String> = HashMap::new();
        let add = |symbols: &mut Vec<LibSymbol>, symbol: LibSymbol| {
            symbols.retain(|existing| existing.name != symbol.name);
            symbols.push(symbol);
        };
        let escaped = |index: usize| {
            let mut symbol = self.symbols[index].symbol.clone();
            symbol.name = escape_string(&symbol.name, EscapeContext::LibId);
            symbol.lib_id.item_name = symbol.name.clone();
            symbol
        };
        for &index in self.map.values().filter(|&&index| self.symbols[index].parent.is_none()) {
            let symbol = escaped(index);
            new_names.insert(index, symbol.name.clone());
            add(&mut symbols, symbol);
        }
        for &index in self.map.values() {
            let Some(parent) = self.symbols[index].parent else { continue };
            let mut symbol = escaped(index);
            if let Some(parent_name) = new_names.get(&parent) {
                symbol.is_derived = true;
                symbol.parent_name = parent_name.clone();
            }
            add(&mut symbols, symbol);
        }
        SymbolLib { symbols, ..SymbolLib::default() }
    }
}

fn load_header(reader: &mut LineReader) -> R<()> {
    while let Some(line) = reader.read_line() {
        if str_compare("$ENDHEADER", line).is_some() {
            return Ok(());
        }
    }
    reader.error("$ENDHEADER not found", &[])
}

fn set_name(symbol: &mut LibSymbol, name: &str) {
    symbol.name = name.to_string();
    symbol.lib_id.item_name = name.to_string();
}

fn load_part(reader: &mut LineReader, major: i32, minor: i32) -> R<(LibSymbol, Vec<LibSymbol>)> {
    let Some(line) = str_compare("DEF", reader.line()) else { return reader.error("invalid symbol definition", reader.line()) };
    let tokens = tokens(line);
    if tokens.len() < 8 {
        return reader.error("invalid symbol definition", line);
    }
    let mut symbol = LibSymbol::new("");
    let name = unescape_string(&tokens[0]);
    let prefix = &tokens[1];
    let mut pos = 4 + name.len() + 1 + prefix.len() + 1 + tokens[2].len() + 1;
    let long = |index: usize, message: &str, pos: usize| tokens[index].parse::<i32>().map_err(|_| reader.error_at(message, pos));
    symbol.pin_name_offset = mils(long(3, "invalid pin offset", pos)?);
    pos += tokens[3].len() + 1;
    let yes_no = |index: usize, pos: usize| match tokens[index].as_str() {
        "Y" => Ok(true),
        "N" => Ok(false),
        _ => Err(reader.error_at("expected Y or N", pos)),
    };
    symbol.show_pin_numbers = yes_no(4, pos)?;
    pos += tokens[4].len() + 1;
    symbol.show_pin_names = yes_no(5, pos)?;
    pos += tokens[5].len() + 1;
    let unit_count = long(6, "invalid unit count", pos)?;
    pos += tokens[6].len() + 1;
    if unit_count >= 1 {
        symbol.unit_count = unit_count;
    }
    if name.is_empty() {
        set_name(&mut symbol, "~");
    } else if let Some(stripped) = name.strip_prefix('~') {
        set_name(&mut symbol, stripped);
        symbol.field_mut(FieldId::Value).expect("a symbol has its mandatory fields").text.visible = false;
    } else {
        set_name(&mut symbol, &name);
    }
    let reference = symbol.field_mut(FieldId::Reference).expect("a symbol has its mandatory fields");
    if prefix == "~" {
        reference.text.text.clear();
        reference.text.visible = false;
    } else {
        reference.set_text(prefix);
    }
    let version = lib_version(major, minor);
    if !(version > 0 && version <= lib_version(2, 2)) {
        symbol.units_locked = match tokens[7].as_str() {
            "L" => true,
            "F" | "0" => false,
            _ => return Err(reader.error_at("expected L, F, or 0", pos)),
        };
    }
    pos += tokens[7].len() + 1;
    if let Some(power) = tokens.get(8) {
        symbol.power = match power.as_str() {
            "P" => PowerKind::Global,
            "N" => PowerKind::Normal,
            _ => return Err(reader.error_at("expected P or N", pos)),
        };
    }
    let mut aliases = Vec::new();
    let mut next = reader.read_line();
    while let Some(line) = next {
        if first(line) == b'#' {
        } else if let Some(rest) = str_compare("Ti", line) {
            next = Some(rest);
            continue;
        } else if str_compare("ALIAS", line).is_some() {
            load_aliases(&symbol, reader, &mut aliases);
        } else if first(line) == b'F' {
            load_field(&mut symbol, reader)?;
        } else if str_compare("DRAW", line).is_some() {
            items::load_draw_entries(&mut symbol, reader, major, minor)?;
        } else if str_compare("$FPLIST", line).is_some() {
            load_footprint_filters(&mut symbol, reader)?;
        } else if str_compare("ENDDEF", line).is_some() {
            symbol.demorgan = symbol.has_legacy_alternate_body_style();
            return Ok((symbol, aliases));
        }
        next = reader.read_line();
    }
    reader.error("missing ENDDEF", &[])
}

fn load_aliases(symbol: &LibSymbol, reader: &LineReader, aliases: &mut Vec<LibSymbol>) {
    let Some(line) = str_compare("ALIAS", reader.line()) else { return };
    for name in tokens(line) {
        let mut alias = LibSymbol::new(&name);
        for id in MANDATORY_FIELDS {
            let parent_field = symbol.field(id).expect("a symbol has its mandatory fields").clone();
            let field = alias.field_mut(id).expect("a symbol has its mandatory fields");
            *field = parent_field;
            if id == FieldId::Value {
                field.set_text(&name);
            }
        }
        alias.demorgan = symbol.has_legacy_alternate_body_style();
        aliases.push(alias);
    }
}

fn scan_int(text: &[u8]) -> Option<i32> {
    let text = std::str::from_utf8(text).ok()?.trim_start();
    let sign = usize::from(text.starts_with(['-', '+']));
    let digits = text[sign..].bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0).then(|| text[..sign + digits].parse().ok()).flatten()
}

fn load_field(symbol: &mut LibSymbol, reader: &LineReader) -> R<()> {
    let line = reader.line();
    if first(line) != b'F' {
        return Ok(());
    }
    let legacy_field_id = scan_int(&line[1..]).filter(|&id| id >= 0);
    let Some(legacy_field_id) = legacy_field_id else { return reader.error("invalid field ID", &line[1..]) };
    let id = match legacy_field_id {
        0 => FieldId::Reference,
        1 => FieldId::Value,
        2 => FieldId::Footprint,
        3 => FieldId::Datasheet,
        _ => FieldId::User,
    };
    let index = if id == FieldId::User {
        let field = Field::new(FieldId::User, "", symbol.next_field_ordinal());
        symbol.fields.push(field);
        symbol.fields.len() - 1
    } else {
        symbol.fields.iter().position(|field| field.id == id).expect("a symbol has its mandatory fields")
    };
    let Some(quote) = line.iter().position(|&c| c == b'"') else { return reader.error("unexpected end of line", &[]) };
    let (mut text, line) = parse_quoted_string(reader, &line[quote..], true)?;
    if id == FieldId::Value {
        text = escape_string(&text, EscapeContext::QuotedStr);
    }
    let field = &mut symbol.fields[index];
    if text == "~" {
        field.set_text("");
    } else {
        field.set_text(&convert_to_new_overbar_notation(&text));
    }
    let (x, line) = parse_int(reader, line)?;
    let (y, line) = parse_int(reader, line)?;
    field.text.pos = V2::new(mils(x), -mils(y));
    let (size, line) = parse_int(reader, line)?;
    let size = mils(size);
    field.text.set_text_size(V2::new(size, size), true);
    let (orient, line) = parse_char(reader, line)?;
    field.text.angle = match orient {
        b'H' => 0.0,
        b'V' => 90.0,
        _ => return reader.error("invalid field text orientation parameter", line),
    };
    let (visible, mut line) = parse_char(reader, line)?;
    field.text.visible = match visible {
        b'V' => true,
        b'I' => false,
        _ => return reader.error("invalid field text visibility parameter", line),
    };
    if !line.is_empty() && first(line) != b'"' {
        let (h_justify, rest) = parse_char(reader, line)?;
        field.text.h_align = match h_justify {
            b'C' => HAlign::Center,
            b'L' => HAlign::Left,
            b'R' => HAlign::Right,
            _ => return reader.error("invalid field text horizontal justification", rest),
        };
        let (attributes, rest) = parse_unquoted_string(reader, rest, false)?;
        line = rest;
        let attributes = attributes.as_bytes();
        if attributes.len() != 3 && attributes.len() != 1 {
            return reader.error("invalid field text attributes size", line);
        }
        field.text.v_align = match attributes[0] {
            b'C' => VAlign::Center,
            b'B' => VAlign::Bottom,
            b'T' => VAlign::Top,
            _ => return reader.error("invalid field text vertical justification", line),
        };
        if attributes.len() == 3 {
            match attributes[1] {
                b'I' => field.text.italic = true,
                b'N' => {}
                _ => return reader.error("invalid field text italic parameter", line),
            }
            match attributes[2] {
                b'B' => field.text.bold = true,
                b'N' => {}
                _ => return reader.error("invalid field text bold parameter", line),
            }
        }
    }
    if id != FieldId::User {
        if id == FieldId::Value {
            let name = symbol.name.clone();
            symbol.fields[index].set_text(&name);
        }
        return Ok(());
    }
    let (field_name, _) = parse_quoted_string(reader, line, true)?;
    if field_name.is_empty() {
        return Ok(());
    }
    let mut candidate = field_name.clone();
    let mut suffix = 0;
    while symbol.field_by_name(&candidate).is_some() {
        suffix += 1;
        candidate = format!("{field_name}_{suffix}");
    }
    symbol.fields[index].set_name(&candidate);
    Ok(())
}

fn load_footprint_filters(symbol: &mut LibSymbol, reader: &mut LineReader) -> R<()> {
    if str_compare("$FPLIST", reader.line()).is_none() {
        return Ok(());
    }
    let mut filters = Vec::new();
    while let Some(line) = reader.read_line() {
        if str_compare("$ENDFPLIST", line).is_some() {
            symbol.fp_filters = filters;
            return Ok(());
        }
        filters.push(parse_unquoted_string(reader, line, false)?.0);
    }
    reader.error("File ended prematurely while loading footprint filters.", &[])
}
