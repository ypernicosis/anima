// Port of KiCad 10.0.8 eeschema/sch_io/kicad_legacy/sch_io_kicad_legacy_helpers.cpp.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyLibError {
    pub message: String,
    pub line_number: usize,
    pub offset: usize,
}

impl fmt::Display for LegacyLibError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} in line {}, offset {}", self.message, self.line_number, self.offset)
    }
}

pub type R<T> = Result<T, LegacyLibError>;

pub struct LineReader<'a> {
    lines: Vec<&'a [u8]>,
    next: usize,
}

impl<'a> LineReader<'a> {
    pub fn new(source: &'a [u8]) -> LineReader<'a> {
        LineReader { lines: source.split_inclusive(|&b| b == b'\n').collect(), next: 0 }
    }

    pub fn read_line(&mut self) -> Option<&'a [u8]> {
        let line = self.lines.get(self.next).copied()?;
        self.next += 1;
        Some(line)
    }

    pub fn line(&self) -> &'a [u8] {
        self.next.checked_sub(1).map_or(&[], |index| self.lines[index])
    }

    pub fn error<T>(&self, message: &str, pos: &[u8]) -> R<T> {
        Err(self.error_at(message, self.line().len().saturating_sub(pos.len())))
    }

    pub fn error_at(&self, message: &str, offset: usize) -> LegacyLibError {
        LegacyLibError { message: message.to_string(), line_number: self.next, offset }
    }
}

pub fn first(s: &[u8]) -> u8 {
    s.first().copied().unwrap_or(0)
}

pub fn is_space(c: u8) -> bool {
    crate::ctext::is_c_space(c)
}

pub fn skip_space(s: &[u8]) -> &[u8] {
    let start = s.iter().position(|&c| !is_space(c)).unwrap_or(s.len());
    &s[start..]
}

pub fn is_eol(c: u8) -> bool {
    c == b'\n' || c == b'\r' || c == 0
}

pub fn from_utf8(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub fn str_compare<'a>(token: &str, line: &'a [u8]) -> Option<&'a [u8]> {
    let len = token.len();
    let matches = line.len() >= len && line[..len].eq_ignore_ascii_case(token.as_bytes());
    let after = first(&line[len.min(line.len())..]);
    (matches && (is_space(after) || after == 0)).then(|| skip_space(&line[len..]))
}

pub fn parse_int<'a>(reader: &LineReader, line: &'a [u8]) -> R<(i32, &'a [u8])> {
    if line.is_empty() {
        return reader.error("unexpected end of line", line);
    }
    let start = line.len() - skip_space(line).len();
    let mut end = start;
    let negative = matches!(line.get(end), Some(b'-'));
    if matches!(line.get(end), Some(b'-' | b'+')) {
        end += 1;
    }
    let digits_start = end;
    let mut value: i64 = 0;
    while let Some(&c) = line.get(end).filter(|c| c.is_ascii_digit()) {
        value = (value * 10 + i64::from(c - b'0')).min(i64::from(u32::MAX) + 1);
        end += 1;
    }
    if end == digits_start {
        return Ok((0, skip_space(line)));
    }
    let value = if negative { -value } else { value };
    if value > i64::from(i32::MAX) || value < i64::from(i32::MIN) {
        return reader.error("invalid integer value", line);
    }
    Ok((value as i32, skip_space(&line[end..])))
}

pub fn parse_char<'a>(reader: &LineReader, line: &'a [u8]) -> R<(u8, &'a [u8])> {
    let token = skip_space(line);
    if token.is_empty() {
        return reader.error("unexpected end of line", token);
    }
    if !is_space(first(&token[1..])) {
        return reader.error("expected single character token", token);
    }
    Ok((token[0], skip_space(&token[2..])))
}

pub fn parse_unquoted_string<'a>(reader: &LineReader, line: &'a [u8], can_be_empty: bool) -> R<(String, &'a [u8])> {
    let token = skip_space(line);
    if token.is_empty() {
        if can_be_empty {
            return Ok((String::new(), line));
        }
        return reader.error("unexpected end of line", line);
    }
    let end = token.iter().position(|&c| is_space(c)).unwrap_or(token.len());
    Ok((from_utf8(&token[..end]), skip_space(&token[end..])))
}

pub fn parse_quoted_string<'a>(reader: &LineReader, line: &'a [u8], can_be_empty: bool) -> R<(String, &'a [u8])> {
    let token = skip_space(line);
    if token.is_empty() {
        if can_be_empty {
            return Ok((String::new(), line));
        }
        return reader.error("unexpected end of line", line);
    }
    if token[0] != b'"' {
        return reader.error("expecting opening quote", line);
    }
    let mut utf8 = Vec::new();
    let mut i = 1;
    while i < token.len() {
        match token[i] {
            b'\\' => {
                i += 1;
                let Some(&escaped) = token.get(i) else { return reader.error("unexpected end of line", line) };
                if escaped != b'"' && escaped != b'\\' {
                    utf8.push(b'\\');
                }
                utf8.push(escaped);
            }
            b'"' => break,
            c => utf8.push(c),
        }
        i += 1;
    }
    let text = from_utf8(&utf8);
    if text.is_empty() && !can_be_empty {
        return reader.error("expected quoted string", line);
    }
    let rest = token.get(i + 1..).unwrap_or(&[]);
    let spaces = rest.iter().take_while(|&&c| c == b' ').count();
    Ok((text, &rest[spaces..]))
}
